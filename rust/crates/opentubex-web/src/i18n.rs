//! Locale messages for the renderer, ported from `static/locales/*.yaml`
//! plus `static/locales/activeLocales.json`.
//!
//! Only the YAML subset those files use is parsed: nested keys indented
//! with spaces, scalar values (plain, single- or double-quoted, and the
//! `|` / `>` block scalars), plain values folded over following indented
//! lines, and `#` comments. No locale file is embedded; the shell loads
//! the YAML text for the chosen code and hands it to [`Locale::from_yaml`],
//! with English as the fallback locale. A small built-in navigation table
//! (English and Indonesian, copied from `en-US.yaml` / `id.yaml`) covers
//! the shell chrome before any file is loaded.

use std::collections::BTreeMap;

/// Pure loader from locale code + YAML texts to a fallback-chained
/// [`Locale`]; the shell fetches the texts (see `locale_load`).
#[path = "locale_load.rs"]
pub mod locale_load;

/// Locale used when a message is missing everywhere else.
pub const DEFAULT_LOCALE: &str = "en-US";

/// Codes from `static/locales/activeLocales.json`, in file order.
pub const ACTIVE_LOCALES: &[&str] = &[
    "en-US", "en-GB", "af", "ar", "az", "be", "bg", "br", "ca", "cs", "cy", "da", "de-DE", "el",
    "eo", "es", "es-AR", "es-MX", "et", "eu", "fa", "fi", "fr-FR", "gl", "he", "hu", "hr", "id",
    "is", "it", "ja", "ko", "lt", "nb-NO", "nl", "nn", "pl", "pt", "pt-BR", "pt-PT", "ro", "ru",
    "sk", "sl", "sr", "sv", "ta", "tr", "uk", "ur", "vi", "zh-CN", "zh-TW",
];

/// Codes with an AI-completion catalog in `static/locales/ai/`
/// (every active locale except `en-US` and `de-DE`, whose human
/// catalogs are complete). The shell fetches these only when the
/// `useAITranslationCompletions` setting is on, mirroring
/// `AI_LOCALES` in `src/renderer/i18n/index.js`.
pub const AI_LOCALES: &[&str] = &[
    "af", "ar", "az", "be", "bg", "br", "ca", "cs", "cy", "da", "el", "en-GB", "eo", "es-AR",
    "es-MX", "es", "et", "eu", "fa", "fi", "fr-FR", "gl", "he", "hr", "hu", "id", "is", "it", "ja",
    "ko", "lt", "nb-NO", "nl", "nn", "pl", "pt-BR", "pt-PT", "pt", "ro", "ru", "sk", "sl", "sr",
    "sv", "ta", "tr", "uk", "ur", "vi", "zh-CN", "zh-TW",
];

/// Navigation labels from `en-US.yaml`, keyed by the English label name.
pub const NAV_LABELS_EN: &[(&str, &str)] = &[
    ("Home", "Home"),
    ("Subscriptions", "Subscriptions"),
    ("History", "History"),
    ("Playlists", "Playlists"),
    ("Settings", "Settings"),
    ("Search", "Search"),
    ("Trending", "Trending"),
    ("Popular", "Most Popular"),
    ("About", "About"),
    ("Downloads", "Downloads"),
    ("Channels", "Channels"),
    ("Stats", "Stats"),
    ("Notes", "Notes"),
    ("Platforms.Other Platforms", "Other platforms"),
    ("Platforms.Short", "Platforms"),
    ("Global.More", "More"),
];

/// Navigation labels from `id.yaml`. `Downloads` has no standalone entry
/// there; `Unduhan` is taken from its `Downloads / Changelog` string.
pub const NAV_LABELS_ID: &[(&str, &str)] = &[
    ("Home", "Beranda"),
    ("Subscriptions", "Langganan"),
    ("History", "Riwayat"),
    ("Playlists", "Daftar Putar"),
    ("Settings", "Pengaturan"),
    ("Search", "Cari"),
    ("Trending", "Sedang Tren"),
    ("Popular", "Paling Populer"),
    ("About", "Tentang"),
    ("Downloads", "Unduhan"),
    ("Channels", "Kanal"),
    ("Stats", "Statistik"),
    ("Notes", "Catatan"),
    ("Platforms.Other Platforms", "Platform lain"),
    ("Platforms.Short", "Platform"),
    ("Global.More", "Lainnya"),
];

/// One locale's messages, flattened to dotted keys (`History.History`),
/// with an optional fallback locale consulted on a miss.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Locale {
    pub code: String,
    pub messages: BTreeMap<String, String>,
    pub fallback: Option<Box<Locale>>,
}

impl Locale {
    /// Parses locale YAML text (the `static/locales/*.yaml` subset).
    /// The code is stored in canonical BCP 47 case (`EN_us` becomes
    /// `en-US`), so plural rules, direction, and the document `lang`
    /// attribute all see the same spelling.
    pub fn from_yaml(code: &str, text: &str) -> Self {
        Self {
            code: normalize_locale_code(code),
            messages: parse_yaml_messages(text),
            fallback: None,
        }
    }

    /// Built-in navigation-only locale for `en`/`en-US`/`en-GB` and
    /// `id`/`id-ID` (the latter falling back to English), else `None`.
    pub fn builtin(code: &str) -> Option<Self> {
        let code = &normalize_locale_code(code);
        let table = match code.as_str() {
            "en" | "en-US" | "en-GB" => NAV_LABELS_EN,
            "id" | "id-ID" => NAV_LABELS_ID,
            _ => return None,
        };
        let mut messages: BTreeMap<String, String> = table
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect();
        // The shell looks nav labels up by their real YAML keys, so
        // the built-in table answers those too before the file loads.
        for (key, value) in table {
            if let Some(dotted) = nav_locale_key(key) {
                messages.insert(dotted.to_owned(), (*value).to_owned());
            }
        }
        let mut locale = Self {
            code: code.to_owned(),
            messages,
            fallback: None,
        };
        if table == NAV_LABELS_ID {
            locale = locale.with_fallback(Self::builtin(DEFAULT_LOCALE)?);
        }
        Some(locale)
    }

    /// Sets the locale consulted when a key is missing here.
    pub fn with_fallback(mut self, fallback: Locale) -> Self {
        self.fallback = Some(Box::new(fallback));
        self
    }

    /// Message for a dotted key, following the fallback chain.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.get_with_code(key).map(|(_, value)| value)
    }

    /// Like [`Locale::get`], plus the code of the locale that supplied
    /// the message (plural rules belong to that locale, not the
    /// requested one). Empty values count as missing, matching
    /// `localeComposition.js`: vue-i18n does not fall back from `''`,
    /// so untranslated keys are stored empty in many locale files.
    fn get_with_code(&self, key: &str) -> Option<(&str, &str)> {
        self.messages
            .get(key)
            .map(String::as_str)
            .filter(|value| !value.is_empty())
            .map(|value| (self.code.as_str(), value))
            .or_else(|| {
                self.fallback
                    .as_deref()
                    .and_then(|next| next.get_with_code(key))
            })
    }

    /// Message for a dotted key, or the key itself when untranslated.
    pub fn t<'a>(&'a self, key: &'a str) -> &'a str {
        self.get(key).unwrap_or(key)
    }

    /// [`Locale::t`] with `{name}` placeholders filled from `vars`.
    pub fn format(&self, key: &str, vars: &[(&str, &str)]) -> String {
        interpolate(self.t(key), vars)
    }

    /// Message for `key`, or `fallback` (the exact English label the
    /// screen used before i18n) when no locale in the chain has it.
    pub fn get_or<'a>(&'a self, key: &str, fallback: &'a str) -> &'a str {
        self.get(key).unwrap_or(fallback)
    }

    /// [`Locale::get_or`] with `{name}` placeholders filled from
    /// `vars`; `fallback` is the English template, placeholders and
    /// all, so a miss renders exactly the old label.
    pub fn format_or(&self, key: &str, fallback: &str, vars: &[(&str, &str)]) -> String {
        interpolate(self.get_or(key, fallback), vars)
    }

    /// Count label (`Global.Counts.*` shape): the locale string may
    /// carry `singular | {count} plural` alternatives, picked by
    /// `count`; `{count}` renders as `display` (compact forms like
    /// `14K` included). `fallback` is the old English template.
    pub fn count_or(&self, key: &str, fallback: &str, count: i64, display: &str) -> String {
        let (code, template) = self
            .get_with_code(key)
            .unwrap_or((DEFAULT_LOCALE, fallback));
        interpolate(
            select_plural_form_for_key(key, code, template, count),
            &[("count", display)],
        )
    }
}

/// Makes `locale` the active locale for screens below the caller in
/// the component tree. The shell calls this once at startup (from the
/// settings locale, loading that code's YAML with English fallback);
/// screens read it through [`tr`] and friends, so no screen prop
/// carries a locale. Until the shell wires this, screens render the
/// English fallback labels.
pub fn provide_locale(locale: Locale) {
    leptos::prelude::provide_context(leptos::prelude::RwSignal::new(locale));
}

/// Replaces the active locale (settings change); `false` when no
/// locale was provided above the caller.
pub fn set_locale(locale: Locale) -> bool {
    use leptos::prelude::{use_context, RwSignal, Set};
    match use_context::<RwSignal<Locale>>() {
        Some(signal) => {
            signal.set(locale);
            true
        }
        None => false,
    }
}

/// Active-locale label for `key`, or the exact English `fallback`
/// when no locale is provided or the key is untranslated. Reading
/// the locale signal subscribes the calling view, so a
/// [`set_locale`] re-renders labels.
pub fn tr(key: &str, fallback: &str) -> String {
    use leptos::prelude::{use_context, RwSignal, With};
    match use_context::<RwSignal<Locale>>() {
        Some(signal) => signal.with(|locale| locale.get_or(key, fallback).to_owned()),
        None => fallback.to_owned(),
    }
}

/// [`tr`] with `{name}` placeholders; `fallback` is the English
/// template.
pub fn tr_format(key: &str, fallback: &str, vars: &[(&str, &str)]) -> String {
    use leptos::prelude::{use_context, RwSignal, With};
    match use_context::<RwSignal<Locale>>() {
        Some(signal) => signal.with(|locale| locale.format_or(key, fallback, vars)),
        None => interpolate(fallback, vars),
    }
}

/// [`tr`] for count labels; see [`Locale::count_or`].
pub fn tr_count(key: &str, fallback: &str, count: i64, display: &str) -> String {
    use leptos::prelude::{use_context, RwSignal, With};
    match use_context::<RwSignal<Locale>>() {
        Some(signal) => signal.with(|locale| locale.count_or(key, fallback, count, display)),
        None => Locale::default().count_or(key, fallback, count, display),
    }
}

/// YAML key carrying a navigation label, for the shell chrome.
pub fn nav_locale_key(label: &str) -> Option<&'static str> {
    Some(match label {
        "Home" => "Home Page.Home",
        "Subscriptions" => "Subscriptions.Subscriptions",
        "Channels" => "Channels.Channels",
        "Trending" => "Trending.Trending",
        "Popular" => "Most Popular",
        "History" => "History.History",
        "Playlists" => "Playlists",
        "Stats" => "Stats.Stats",
        "Notes" => "Timestamp Notes.Notes",
        "Downloads" => "About.Downloads",
        "Settings" => "Settings.Settings",
        "About" => "About.About",
        _ => return None,
    })
}

/// Built-in navigation label for `code` (`id`/`id-ID`, else English),
/// falling back to the English label, `None` for an unknown key.
pub fn nav_label(code: &str, key: &str) -> Option<&'static str> {
    let table = if language_of(code).eq_ignore_ascii_case("id") {
        NAV_LABELS_ID
    } else {
        NAV_LABELS_EN
    };
    table
        .iter()
        .chain(NAV_LABELS_EN)
        .find(|(name, _)| *name == key)
        .map(|(_, label)| *label)
}

/// Next code to try when `code` has no file: `id-ID` -> `id` -> `en-US`.
pub fn fallback_code(code: &str) -> Option<&str> {
    let code = code.trim();
    if code.eq_ignore_ascii_case(DEFAULT_LOCALE) {
        None
    } else if let Some((language, _)) = code.rsplit_once('-').filter(|(lang, _)| !lang.is_empty()) {
        Some(language)
    } else {
        Some(DEFAULT_LOCALE)
    }
}

/// Text direction for a locale code, mirroring
/// `isLocaleRightToLeft` in `src/renderer/App.vue` for the shipped
/// catalogs, plus the other RTL languages and an explicit script
/// subtag (`az-Arab` is RTL, `ku-Latn` is not) so a future catalog
/// flips correctly without another edit here.
pub fn locale_direction(code: &str) -> &'static str {
    let code = code.trim().replace('_', "-").to_ascii_lowercase();
    let parts: Vec<&str> = code.split('-').collect();
    let language = parts.first().copied().unwrap_or_default();
    // Only a script subtag (right after the language, or after an
    // extlang) decides direction: `ar-u-nu-latn` is still RTL and
    // `en-u-nu-arab` is still LTR, whatever numbering system the
    // extension names. An explicit script overrides the language
    // default (`ur-Deva` and `fa-Cyrl` read left to right).
    let script = match parts.get(1) {
        Some(part) if part.len() == 4 && part.chars().all(|c| c.is_ascii_alphabetic()) => {
            Some(*part)
        }
        Some(part) if part.len() == 3 && part.chars().all(|c| c.is_ascii_alphabetic()) => parts
            .get(2)
            .copied()
            .filter(|part| part.len() == 4 && part.chars().all(|c| c.is_ascii_alphabetic())),
        _ => None,
    };
    if let Some(script) = script {
        return match script {
            "adlm" | "arab" | "hatr" | "hebr" | "mand" | "merc" | "mero" | "nbat" | "nkoo"
            | "palm" | "phlp" | "rohg" | "samr" | "sarb" | "syrc" | "thaa" => "rtl",
            _ => "ltr",
        };
    }
    match language {
        "ar" | "azb" | "ckb" | "dv" | "fa" | "he" | "iw" | "ji" | "ku" | "nqo" | "prs" | "ps"
        | "sd" | "ug" | "ur" | "yi" => "rtl",
        _ => "ltr",
    }
}

/// Canonical BCP 47 case for a locale code: language lowercase,
/// script titlecase, region uppercase, `_` becomes `-`, surrounding
/// whitespace dropped. `zh-hant-tw` becomes `zh-Hant-TW`.
pub fn normalize_locale_code(code: &str) -> String {
    // A singleton subtag (`u`, `t`, private-use `x`, grandfathered
    // `i`) opens an extension: everything after it is lowercase,
    // so `en-US-u-ca-buddhist` keeps `ca`, not a region-like `CA`.
    let mut extension = false;
    code.trim()
        .replace('_', "-")
        .split('-')
        .filter(|part| !part.is_empty())
        .enumerate()
        .map(|(index, part)| {
            if index == 0 {
                extension = part.len() == 1;
                part.to_ascii_lowercase()
            } else if extension {
                part.to_ascii_lowercase()
            } else if part.len() == 1 {
                extension = true;
                part.to_ascii_lowercase()
            } else if part.len() == 4 && part.chars().all(|c| c.is_ascii_alphabetic()) {
                let lower = part.to_ascii_lowercase();
                format!("{}{}", lower[..1].to_ascii_uppercase(), &lower[1..])
            } else if (part.len() == 2 && part.chars().all(|c| c.is_ascii_alphabetic()))
                || (part.len() == 3 && part.chars().all(|c| c.is_ascii_digit()))
            {
                part.to_ascii_uppercase()
            } else {
                part.to_ascii_lowercase()
            }
        })
        .collect::<Vec<_>>()
        .join("-")
}

/// Codes listed in `activeLocales.json` text (a JSON array of strings).
pub fn parse_active_locales(json: &str) -> Vec<String> {
    let mut codes = Vec::new();
    let mut rest = json;
    while let Some(start) = rest.find('"') {
        rest = &rest[start + 1..];
        match rest.find('"') {
            Some(end) => {
                codes.push(rest[..end].to_owned());
                rest = &rest[end + 1..];
            }
            None => break,
        }
    }
    codes
}

/// Picks the `a | b | c` form for `count`, mirroring
/// `src/renderer/i18n/plurals.js`: when the message carries exactly
/// one form per CLDR plural category of `code` (in zero/one/two/few/
/// many/other order), the category of `|count|` picks the form;
/// otherwise vue-i18n's built-in rule applies (`singular | plural`,
/// and `zero | singular | plural` for three forms).
pub fn select_plural_form<'a>(code: &str, template: &'a str, count: i64) -> &'a str {
    let forms: Vec<&str> = template.split(" | ").collect();
    if forms.len() == 1 {
        return template;
    }
    let categories = plural_categories(code);
    if forms.len() == categories.len() {
        let category = plural_category(code, count.unsigned_abs());
        if let Some(index) = categories.iter().position(|known| *known == category) {
            return forms[index];
        }
    }
    match forms.len() {
        2 => forms[usize::from(count != 1)],
        3 => {
            forms[match count {
                0 => 0,
                1 => 1,
                _ => 2,
            }]
        }
        _ => forms[if count == 1 { 0 } else { forms.len() - 1 }],
    }
}

/// Messages only shown for counts of at least two, mirroring
/// `MULTIPLE_ONLY_PLURAL_PATHS` in `plurals.js`: their translations
/// may omit the categories that cannot occur in that range (an
/// Arabic close-tabs message carries two/few/many/other, four
/// forms for six categories).
const MULTIPLE_ONLY_PLURAL_KEYS: &[&str] = &[
    "Close Window Confirmation.Message",
    "Close Multiple Tabs Confirmation.Message",
    "Close Multiple Tabs Confirmation.Close Tabs",
    "Load Multiple Tabs Confirmation.Message",
    "Load Multiple Tabs Confirmation.Load Tabs",
    "Unload Multiple Tabs Confirmation.Message",
    "Unload Multiple Tabs Confirmation.Unload Tabs",
    "Context Menu.Close Multiple Tabs",
    "Context Menu.Duplicate Multiple Tabs",
    "Twitch Chat.Notices.Subscription Months",
];

/// Categories reachable at counts of at least two, in translation
/// order. Languages whose `one` also covers 21, 101, and the like
/// keep every category, so their messages are never abbreviated.
fn multiple_only_categories(code: &str) -> &'static [&'static str] {
    match language_of(code).to_ascii_lowercase().as_str() {
        "ar" | "cy" => &["two", "few", "many", "other"],
        "pl" => &["few", "many"],
        "cs" | "ro" | "sk" => &["few", "other"],
        "he" => &["two", "other"],
        "ca" | "es" | "fr" | "it" | "pt" => &["many", "other"],
        "be" | "br" | "hr" | "is" | "lt" | "ru" | "sl" | "sr" | "uk" => plural_categories(code),
        _ => &["other"],
    }
}

/// [`select_plural_form`], expanding an abbreviated multiple-only
/// message (see [`MULTIPLE_ONLY_PLURAL_KEYS`]) the way
/// `expandMultipleOnlyPluralMessages` does: a count whose category
/// was omitted takes the first form.
fn select_plural_form_for_key<'a>(key: &str, code: &str, template: &'a str, count: i64) -> &'a str {
    if MULTIPLE_ONLY_PLURAL_KEYS.contains(&key) {
        let forms: Vec<&str> = template.split(" | ").collect();
        let multiple = multiple_only_categories(code);
        if forms.len() == multiple.len() && multiple.len() != plural_categories(code).len() {
            let category = plural_category(code, count.unsigned_abs());
            return multiple
                .iter()
                .position(|known| *known == category)
                .map(|index| forms[index])
                .unwrap_or(forms[0]);
        }
    }
    select_plural_form(code, template, count)
}

/// CLDR plural categories used by integer counts in `code`, in the
/// order translations write them (sampled like `plurals.js`, so
/// fraction-only categories are absent). Unknown languages get the
/// common `one | other` pair.
fn plural_categories(code: &str) -> &'static [&'static str] {
    match language_of(code).to_ascii_lowercase().as_str() {
        "ar" | "cy" => &["zero", "one", "two", "few", "many", "other"],
        "br" => &["one", "two", "few", "many", "other"],
        "sl" => &["one", "two", "few", "other"],
        "be" | "pl" | "ru" | "uk" => &["one", "few", "many"],
        "ca" | "es" | "fr" | "it" | "pt" => &["one", "many", "other"],
        "cs" | "hr" | "lt" | "ro" | "sk" | "sr" => &["one", "few", "other"],
        "he" => &["one", "two", "other"],
        "id" | "ja" | "ko" | "vi" | "zh" => &["other"],
        _ => &["one", "other"],
    }
}

fn language_of(code: &str) -> &str {
    code.trim().split(['-', '_']).next().unwrap_or(code)
}

/// CLDR integer plural category of `n` for the languages in
/// [`plural_categories`]; everything else is `one` for 1.
fn plural_category(code: &str, n: u64) -> &'static str {
    let (mod10, mod100) = (n % 10, n % 100);
    let millions = n != 0 && n % 1_000_000 == 0;
    let language = language_of(code).to_ascii_lowercase();
    match language.as_str() {
        "ar" => match n {
            0 => "zero",
            1 => "one",
            2 => "two",
            _ if (3..=10).contains(&mod100) => "few",
            _ if (11..=99).contains(&mod100) => "many",
            _ => "other",
        },
        "cy" => match n {
            0 => "zero",
            1 => "one",
            2 => "two",
            3 => "few",
            6 => "many",
            _ => "other",
        },
        "br" => {
            if mod10 == 1 && !matches!(mod100, 11 | 71 | 91) {
                "one"
            } else if mod10 == 2 && !matches!(mod100, 12 | 72 | 92) {
                "two"
            } else if matches!(mod10, 3 | 4 | 9)
                && !(10..=19).contains(&mod100)
                && !(70..=79).contains(&mod100)
                && !(90..=99).contains(&mod100)
            {
                "few"
            } else if millions {
                "many"
            } else {
                "other"
            }
        }
        "sl" => match mod100 {
            1 => "one",
            2 => "two",
            3 | 4 => "few",
            _ => "other",
        },
        "he" => match n {
            1 => "one",
            2 => "two",
            _ => "other",
        },
        "be" | "ru" | "uk" | "hr" | "sr" => {
            if mod10 == 1 && mod100 != 11 {
                "one"
            } else if (2..=4).contains(&mod10) && !(12..=14).contains(&mod100) {
                "few"
            } else if matches!(language.as_str(), "hr" | "sr") {
                "other"
            } else {
                "many"
            }
        }
        "pl" => {
            if n == 1 {
                "one"
            } else if (2..=4).contains(&mod10) && !(12..=14).contains(&mod100) {
                "few"
            } else {
                "many"
            }
        }
        "cs" | "sk" => match n {
            1 => "one",
            2..=4 => "few",
            _ => "other",
        },
        "lt" => {
            if mod10 == 1 && !(11..=19).contains(&mod100) {
                "one"
            } else if (2..=9).contains(&mod10) && !(11..=19).contains(&mod100) {
                "few"
            } else {
                "other"
            }
        }
        "ro" => {
            if n == 1 {
                "one"
            } else if n == 0 || (1..=19).contains(&mod100) {
                "few"
            } else {
                "other"
            }
        }
        // Persian and French/Portuguese count 0 as `one`, except
        // European Portuguese, where 0 is `other`.
        "fa" if n <= 1 => "one",
        "is" if mod10 == 1 && mod100 != 11 => "one",
        "fr" | "pt"
            if n <= 1
                && !(language == "pt"
                    && code
                        .split(['-', '_'])
                        .nth(1)
                        .is_some_and(|region| region.eq_ignore_ascii_case("pt"))) =>
        {
            "one"
        }
        "ca" | "es" | "fr" | "it" | "pt" if millions => "many",
        "id" | "ja" | "ko" | "vi" | "zh" => "other",
        _ if n == 1 => "one",
        _ => "other",
    }
}

/// Replaces `{name}` placeholders with values from `vars`; unknown
/// placeholders are left as written.
pub fn interpolate(template: &str, vars: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) => {
                let name = &after[..close];
                match vars.iter().find(|(key, _)| *key == name) {
                    Some((_, value)) => out.push_str(value),
                    None => {
                        out.push('{');
                        out.push_str(name);
                        out.push('}');
                    }
                }
                rest = &after[close + 1..];
            }
            None => {
                out.push_str(&rest[open..]);
                return out;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Largest locale YAML accepted. The biggest shipped catalog is
/// about 570 KiB, so this is generous headroom; a fetch that
/// returns something far larger (an error page, a wrong asset)
/// parses as no messages and the caller falls back instead of
/// allocating without bound.
pub const MAX_LOCALE_YAML_BYTES: usize = 4 * 1024 * 1024;

/// Most messages kept from one catalog (en-US has under 5,000).
pub const MAX_LOCALE_MESSAGES: usize = 16_384;

/// Longest single message kept; longer values are truncated. A
/// quoted scalar still open after 8 KiB is dropped as missing
/// instead (rescanning it per line would otherwise be quadratic).
pub const MAX_LOCALE_VALUE_BYTES: usize = 64 * 1024;

/// Flattens locale YAML into dotted-key messages. Lines outside the
/// supported subset are skipped rather than failing the whole file.
/// Oversized input yields no messages; see [`MAX_LOCALE_YAML_BYTES`].
pub fn parse_yaml_messages(text: &str) -> BTreeMap<String, String> {
    if text.len() > MAX_LOCALE_YAML_BYTES {
        return BTreeMap::new();
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut messages: BTreeMap<String, String> = BTreeMap::new();
    // (indent, key) of each open parent mapping.
    let mut stack: Vec<(usize, String)> = Vec::new();
    // Last scalar written, for plain values folded onto following lines.
    let mut last: Option<(usize, String)> = None;
    // Open block scalar: (key indent, dotted key, folded, strip final
    // newline, block indent once known, pending blank lines).
    let mut block: Option<(usize, String, bool, bool, Option<usize>, usize)> = None;
    // Quoted scalar not yet closed on its first line: (dotted key, quote).
    let mut pending_quote: Option<(String, char)> = None;

    for raw in text.lines() {
        let line = raw.trim_end();
        let indent = line.len() - line.trim_start_matches(' ').len();
        let content = &line[indent..];

        if let Some((key_indent, key, folded, strip, block_indent, blanks)) = &mut block {
            if content.is_empty() {
                *blanks += 1;
                continue;
            }
            if indent > *key_indent {
                let base = *block_indent.get_or_insert(indent);
                let text = if indent >= base {
                    &line[base..]
                } else {
                    content
                };
                if let Some(value) = messages.get_mut(key) {
                    if value.is_empty() {
                        // Leading blank lines survive as newlines.
                        for _ in 0..*blanks {
                            value.push('\n');
                        }
                    } else if *blanks > 0 {
                        // Folded: one blank line is one newline.
                        // Literal: blank lines add their own newline.
                        let newlines = if *folded { *blanks } else { *blanks + 1 };
                        for _ in 0..newlines {
                            value.push('\n');
                        }
                    } else if *folded && indent <= base {
                        value.push(' ');
                    } else {
                        value.push('\n');
                    }
                    value.push_str(text.trim_end());
                    truncate_value(value);
                }
                *blanks = 0;
                continue;
            }
            // Dedent ends the block; clip chomping (`|`, `>`) keeps
            // exactly one trailing newline, strip (`|-`, `>-`) none.
            if !*strip {
                if let Some(value) = messages.get_mut(key) {
                    if !value.is_empty() && !value.ends_with('\n') {
                        value.push('\n');
                    }
                }
            }
            block = None;
        }

        if let Some((dotted, quote)) = &pending_quote {
            if content.is_empty() {
                // A blank line inside a quoted scalar is a newline.
                if let Some(value) = messages.get_mut(dotted) {
                    if !value.ends_with('\n') {
                        value.push('\n');
                    }
                }
            } else if let Some(value) = messages.get_mut(dotted) {
                if !value.ends_with('\n') {
                    value.push(' ');
                }
                value.push_str(content.trim());
                // Only a line carrying the quote can close the
                // scalar; rescanning the whole value on every line
                // would be quadratic. The length backstop covers
                // lines that carry an escaped quote every time.
                if value.len() > 8 * 1024 {
                    value.clear();
                    pending_quote = None;
                } else if content.contains(*quote) {
                    if let Some((parsed, _)) = read_quoted(value, *quote) {
                        *value = parsed;
                        pending_quote = None;
                    }
                }
            }
            continue;
        }

        if content.is_empty() || content.starts_with('#') {
            continue;
        }
        if messages.len() >= MAX_LOCALE_MESSAGES {
            break;
        }

        let Some((key, value)) = split_key_value(content) else {
            // Continuation of a plain scalar folded over several lines.
            if let Some((key_indent, dotted)) = &last {
                if indent > *key_indent {
                    if let Some(existing) = messages.get_mut(dotted) {
                        existing.push(' ');
                        existing.push_str(content.trim());
                        truncate_value(existing);
                    }
                }
            }
            continue;
        };

        if key.len() > 1024 {
            last = None;
            continue;
        }
        while stack.last().is_some_and(|(parent, _)| *parent >= indent) {
            stack.pop();
        }
        let mut dotted: Vec<&str> = stack.iter().map(|(_, name)| name.as_str()).collect();
        dotted.push(&key);
        let dotted = dotted.join(".");

        let value = value.trim();
        if value.is_empty() {
            stack.push((indent, key));
            last = None;
        } else if matches!(value, "|" | ">" | "|-" | ">-" | "|+" | ">+") {
            messages.insert(dotted.clone(), String::new());
            block = Some((
                indent,
                dotted,
                value.starts_with('>'),
                value.ends_with('-'),
                None,
                0,
            ));
            last = None;
        } else {
            let quote = value.chars().next().filter(|c| *c == '\'' || *c == '"');
            if let Some(quote) = quote.filter(|q| read_quoted(value, *q).is_none()) {
                messages.insert(dotted.clone(), value.to_owned());
                pending_quote = Some((dotted, quote));
                last = None;
            } else {
                messages.insert(dotted.clone(), unquote(value));
                last = Some((indent, dotted));
            }
        }
    }
    // A quoted scalar never closed (truncated file) is missing,
    // not a label still wearing its opening quote.
    if let Some((dotted, _)) = &pending_quote {
        if let Some(value) = messages.get_mut(dotted) {
            value.clear();
        }
    }
    if let Some((_, key, _, strip, _, _)) = &block {
        if !strip {
            if let Some(value) = messages.get_mut(key) {
                if !value.is_empty() && !value.ends_with('\n') {
                    value.push('\n');
                }
            }
        }
    }
    messages
}

/// Splits `key: value` / `key:` at the mapping colon, honouring a quoted
/// key; `None` when the line is not a mapping entry.
fn split_key_value(content: &str) -> Option<(String, &str)> {
    if let Some(quote) = content.chars().next().filter(|c| *c == '\'' || *c == '"') {
        let (key, rest) = read_quoted(content, quote)?;
        let rest = rest.strip_prefix(':')?;
        if rest.is_empty() || rest.starts_with(' ') {
            return Some((key, rest));
        }
        return None;
    }
    if let Some(key) = content.strip_suffix(':') {
        if !key.contains(": ") {
            return Some((key.trim().to_owned(), ""));
        }
    }
    let (key, value) = content.split_once(": ")?;
    Some((key.trim().to_owned(), value))
}

/// Reads a quoted scalar at the start of `text`, returning its value and
/// the remainder after the closing quote.
fn read_quoted(text: &str, quote: char) -> Option<(String, &str)> {
    let mut value = String::new();
    let mut chars = text[quote.len_utf8()..].char_indices().peekable();
    while let Some((offset, ch)) = chars.next() {
        match ch {
            '\\' if quote == '"' => match chars.next() {
                Some((_, 'n')) => value.push('\n'),
                Some((_, 't')) => value.push('\t'),
                Some((_, 'r')) => value.push('\r'),
                Some((_, '0')) => value.push('\0'),
                Some((_, 'a')) => value.push('\u{7}'),
                Some((_, 'b')) => value.push('\u{8}'),
                Some((_, 'v')) => value.push('\u{b}'),
                Some((_, 'f')) => value.push('\u{c}'),
                Some((_, 'e')) => value.push('\u{1b}'),
                Some((_, 'N')) => value.push('\u{85}'),
                Some((_, '_')) => value.push('\u{a0}'),
                Some((_, 'L')) => value.push('\u{2028}'),
                Some((_, 'P')) => value.push('\u{2029}'),
                // Hex escapes (`\xXX`, `\uXXXX`, `\UXXXXXXXX`);
                // a malformed one invalidates the scalar instead
                // of rendering as literal `uXXXX` text.
                Some((_, kind @ ('x' | 'u' | 'U'))) => {
                    let digits = match kind {
                        'x' => 2,
                        'u' => 4,
                        _ => 8,
                    };
                    let mut code = 0u32;
                    for _ in 0..digits {
                        let digit = chars.next()?.1.to_digit(16)?;
                        code = code * 16 + digit;
                    }
                    value.push(char::from_u32(code)?);
                }
                Some((_, other)) => value.push(other),
                None => return None,
            },
            _ if ch == quote => {
                // A doubled '' inside single quotes is an escaped quote.
                if quote == '\'' && chars.peek().is_some_and(|(_, next)| *next == '\'') {
                    chars.next();
                    value.push('\'');
                } else {
                    return Some((value, &text[quote.len_utf8() + offset + 1..]));
                }
            }
            _ => value.push(ch),
        }
    }
    None
}

fn truncate_value(value: &mut String) {
    if value.len() > MAX_LOCALE_VALUE_BYTES {
        let mut end = MAX_LOCALE_VALUE_BYTES;
        while !value.is_char_boundary(end) {
            end -= 1;
        }
        value.truncate(end);
    }
}

/// Value of a scalar: unquotes it, or strips a trailing ` #comment`
/// from a plain scalar. Plain YAML `null`/`~`/`false` are not
/// translations (`hasTranslationValue` in `localeComposition.js`
/// treats them as missing), so they become the empty string that
/// [`Locale::get`] falls back from.
fn unquote(value: &str) -> String {
    if let Some(quote) = value.chars().next().filter(|c| *c == '\'' || *c == '"') {
        if let Some((mut parsed, _)) = read_quoted(value, quote) {
            truncate_value(&mut parsed);
            return parsed;
        }
    }
    // `Key: # comment` is a null value with a comment, not the
    // comment text as a label.
    if value.starts_with('#') {
        return String::new();
    }
    let plain = match value.find(" #") {
        Some(at) => value[..at].trim_end(),
        None => value,
    };
    if matches!(
        plain,
        "~" | "null" | "Null" | "NULL" | "false" | "False" | "FALSE"
    ) {
        String::new()
    } else {
        let mut plain = plain.to_owned();
        truncate_value(&mut plain);
        plain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EN: &str = "\
# comment
Locale Name: English (US)
History:
  History: History
  Empty: Your history list is currently empty.
Settings:
  Title: \"Settings and profiles\"
  Hint: 'It''s here'
About:
  About: About
  Licensed: Licensed under the {licenseLink}
Folded: A download is still running. Restart
  anyway?
Block: |
  First line
  Second: with colon
Wrapped: 'first part
  second part'
";

    #[test]
    fn parses_nested_quoted_and_folded() {
        let locale = Locale::from_yaml("en-US", EN);
        assert_eq!(locale.get("Locale Name"), Some("English (US)"));
        assert_eq!(locale.get("History.History"), Some("History"));
        assert_eq!(
            locale.get("History.Empty"),
            Some("Your history list is currently empty.")
        );
        assert_eq!(locale.get("Settings.Title"), Some("Settings and profiles"));
        assert_eq!(locale.get("Settings.Hint"), Some("It's here"));
        assert_eq!(
            locale.get("Folded"),
            Some("A download is still running. Restart anyway?")
        );
        assert_eq!(
            locale.get("Block"),
            Some("First line\nSecond: with colon\n")
        );
        assert_eq!(locale.get("Wrapped"), Some("first part second part"));
        assert_eq!(locale.get("History"), None);
    }

    #[test]
    fn quoted_keys_and_comments() {
        let locale = Locale::from_yaml(
            "id",
            "Search Filters:\n  '< 3 minutes': '< 3 menit' # short\n  Plain: value # note\n",
        );
        assert_eq!(locale.get("Search Filters.< 3 minutes"), Some("< 3 menit"));
        assert_eq!(locale.get("Search Filters.Plain"), Some("value"));
    }

    #[test]
    fn fallback_chain_to_english() {
        let id = Locale::from_yaml("id", "History:\n  History: 'Riwayat'\n")
            .with_fallback(Locale::from_yaml("en-US", EN));
        assert_eq!(id.t("History.History"), "Riwayat");
        assert_eq!(id.t("About.About"), "About");
        assert_eq!(id.t("No.Such.Key"), "No.Such.Key");
        assert_eq!(fallback_code("id-ID"), Some("id"));
        assert_eq!(fallback_code("id"), Some("en-US"));
        assert_eq!(fallback_code("en-US"), None);
        assert_eq!(fallback_code("en"), Some("en-US"));
    }

    #[test]
    fn interpolation_fills_known_names_only() {
        assert_eq!(
            interpolate(
                "About {appName}, {count} left, {missing}",
                &[("appName", "OpenTubeX"), ("count", "3")]
            ),
            "About OpenTubeX, 3 left, {missing}"
        );
        let locale = Locale::from_yaml("en-US", EN);
        assert_eq!(
            locale.format("About.Licensed", &[("licenseLink", "AGPLv3")]),
            "Licensed under the AGPLv3"
        );
    }

    #[test]
    fn builtin_nav_labels() {
        assert_eq!(nav_label("id-ID", "Home"), Some("Beranda"));
        assert_eq!(nav_label("id", "Popular"), Some("Paling Populer"));
        assert_eq!(nav_label("fr-FR", "Settings"), Some("Settings"));
        assert_eq!(nav_label("id", "Nope"), None);
        let id = Locale::builtin("id-ID").expect("builtin id");
        assert_eq!(id.t("Search"), "Cari");
        assert!(Locale::builtin("fr-FR").is_none());
    }

    #[test]
    fn label_fallback_is_exact_english() {
        // No locale at all, and a locale missing the key, both render
        // the screen's old English label verbatim.
        let empty = Locale::default();
        assert_eq!(empty.get_or("History.History", "History"), "History");
        assert_eq!(
            empty.format_or(
                "Downloads.Total Size",
                "Total Size: {size}",
                &[("size", "1.5 KiB")]
            ),
            "Total Size: 1.5 KiB"
        );
        assert_eq!(
            empty.count_or("Global.Counts.View Count", "{count} views", 1, "1"),
            "1 views"
        );
        // Outside a component tree there is no provided locale.
        assert_eq!(tr("History.History", "History"), "History");
        assert_eq!(
            tr_count("Global.Counts.View Count", "{count} views", 14_000, "14K"),
            "14K views"
        );
    }

    #[test]
    fn indonesian_locale_labels_and_counts() {
        let id = Locale::from_yaml(
            "id",
            "History:\n  History: 'Riwayat'\nGlobal:\n  Counts:\n    View Count: 1 ditonton | {count} ditonton\n",
        )
        .with_fallback(Locale::from_yaml("en-US", EN));
        assert_eq!(id.get_or("History.History", "History"), "Riwayat");
        // Missing in id, present in the English fallback locale.
        assert_eq!(id.get_or("About.About", "About"), "About");
        // Missing everywhere: the screen's English label.
        assert_eq!(id.get_or("Stats.Breakdown", "Breakdown"), "Breakdown");
        assert_eq!(
            id.count_or("Global.Counts.View Count", "{count} views", 1, "1"),
            "1 ditonton"
        );
        assert_eq!(
            id.count_or("Global.Counts.View Count", "{count} views", 14_000, "14K"),
            "14K ditonton"
        );
    }

    #[test]
    fn provided_locale_drives_tr() {
        let owner = leptos::prelude::Owner::new();
        owner.set();
        assert_eq!(tr("History.History", "History"), "History");
        provide_locale(Locale::from_yaml("id", "History:\n  History: 'Riwayat'\n"));
        assert_eq!(tr("History.History", "History"), "Riwayat");
        assert!(set_locale(Locale::builtin("id").expect("builtin id")));
        assert_eq!(tr("Search", "Search"), "Cari");
        owner.unset();
    }

    #[test]
    fn direction_follows_rtl_languages() {
        for code in ["ar", "fa", "he", "ur", "yi", "ku", "ar-EG", "fa_IR"] {
            assert_eq!(locale_direction(code), "rtl", "{code}");
        }
        for code in ["en-US", "id", "id-ID", ""] {
            assert_eq!(locale_direction(code), "ltr", "{code}");
        }
        // Every RTL code we ship must flip; no other active code may.
        for code in ACTIVE_LOCALES {
            let rtl = matches!(*code, "ar" | "fa" | "he" | "ur");
            assert_eq!(locale_direction(code) == "rtl", rtl, "{code}");
        }
    }

    #[test]
    fn tr_closure_reruns_on_locale_change() {
        use leptos::prelude::{GetUntracked, Memo};
        let owner = leptos::prelude::Owner::new();
        owner.set();
        provide_locale(Locale::builtin(DEFAULT_LOCALE).expect("builtin en"));
        // The shape chrome labels must use: a closure reading
        // `tr`, re-run when the locale signal changes. A bare
        // `tr(...)` string keeps the startup locale forever.
        let seen = Memo::new(move |_| tr("Search", "Search"));
        assert_eq!(seen.get_untracked(), "Search");
        assert!(set_locale(Locale::builtin("id").expect("builtin id")));
        assert_eq!(seen.get_untracked(), "Cari");
        owner.unset();
    }

    #[test]
    fn active_locales_list() {
        assert_eq!(
            parse_active_locales("[\"en-US\", \"id\"]"),
            vec!["en-US".to_owned(), "id".to_owned()]
        );
        assert!(ACTIVE_LOCALES.contains(&"id"));
        assert_eq!(ACTIVE_LOCALES.first(), Some(&DEFAULT_LOCALE));
    }
    #[test]
    fn plural_forms_follow_cldr_then_vue_default() {
        // Three forms in Polish are one | few | many, not zero | one | other.
        let pl = Locale::from_yaml(
            "pl",
            "Votes: '{count} glos | {count} glosy | {count} glosow'\n",
        );
        assert_eq!(pl.count_or("Votes", "x", 1, "1"), "1 glos");
        assert_eq!(pl.count_or("Votes", "x", 2, "2"), "2 glosy");
        assert_eq!(pl.count_or("Votes", "x", 5, "5"), "5 glosow");
        assert_eq!(pl.count_or("Votes", "x", 22, "22"), "22 glosy");
        assert_eq!(pl.count_or("Votes", "x", 12, "12"), "12 glosow");
        assert_eq!(pl.count_or("Votes", "x", 0, "0"), "0 glosow");
        // English three forms keep vue-i18n's zero | singular | plural.
        let en = Locale::from_yaml("en-US", "Soon: 'now | {count} second | {count} seconds'\n");
        assert_eq!(en.count_or("Soon", "x", 0, "0"), "now");
        assert_eq!(en.count_or("Soon", "x", 1, "1"), "1 second");
        assert_eq!(en.count_or("Soon", "x", 3, "3"), "3 seconds");
        // Indonesian has one CLDR category, so two forms use the
        // built-in singular | plural rule (real id.yaml shape).
        let id = Locale::from_yaml("id", "Views: '1 ditonton | {count} ditonton'\n");
        assert_eq!(id.count_or("Views", "x", 1, "1"), "1 ditonton");
        assert_eq!(id.count_or("Views", "x", 2, "2"), "2 ditonton");
        // A message supplied by the English fallback uses English
        // rules even under a Polish locale.
        let pl_en = Locale::from_yaml("pl", "Other: x\n").with_fallback(en);
        assert_eq!(pl_en.count_or("Soon", "x", 0, "0"), "now");
        // Persian counts 0 as one; Icelandic one also covers 21
        // and 101 but not 11; European Portuguese 0 is other
        // while generic Portuguese 0 is one (Intl.PluralRules).
        let fa = Locale::from_yaml("fa", "Views: '{count} one | {count} other'\n");
        assert_eq!(fa.count_or("Views", "x", 0, "0"), "0 one");
        let is = Locale::from_yaml("is", "Views: '{count} one | {count} other'\n");
        assert_eq!(is.count_or("Views", "x", 21, "21"), "21 one");
        assert_eq!(is.count_or("Views", "x", 11, "11"), "11 other");
        let pt_pt = Locale::from_yaml(
            "pt-PT",
            "Views: '{count} one | {count} many | {count} other'\n",
        );
        assert_eq!(pt_pt.count_or("Views", "x", 0, "0"), "0 other");
        assert_eq!(pt_pt.count_or("Views", "x", 1, "1"), "1 one");
        let pt = Locale::from_yaml(
            "pt",
            "Views: '{count} one | {count} many | {count} other'\n",
        );
        assert_eq!(pt.count_or("Views", "x", 0, "0"), "0 one");
        // Multiple-only messages omit unreachable categories:
        // Arabic four forms are two | few | many | other, and a
        // Hebrew two-form message is two | other, not the
        // singular | plural default.
        let ar = Locale::from_yaml(
            "ar",
            "Close Multiple Tabs Confirmation:\n  Message: 'two {count} | few {count} | many {count} | other {count}'\n",
        );
        let key = "Close Multiple Tabs Confirmation.Message";
        assert_eq!(ar.count_or(key, "x", 2, "2"), "two 2");
        assert_eq!(ar.count_or(key, "x", 5, "5"), "few 5");
        assert_eq!(ar.count_or(key, "x", 20, "20"), "many 20");
        assert_eq!(ar.count_or(key, "x", 100, "100"), "other 100");
        let he = Locale::from_yaml(
            "he",
            "Close Multiple Tabs Confirmation:\n  Message: 'two {count} | other {count}'\n",
        );
        assert_eq!(he.count_or(key, "x", 2, "2"), "two 2");
        assert_eq!(he.count_or(key, "x", 3, "3"), "other 3");
    }

    #[test]
    fn empty_translation_falls_back() {
        let af = Locale::from_yaml("af", "Search: ''\nHome: Tuis\n")
            .with_fallback(Locale::from_yaml("en-US", "Search: Search\nHome: Home\n"));
        assert_eq!(af.t("Search"), "Search");
        assert_eq!(af.t("Home"), "Tuis");
    }

    #[test]
    fn block_scalar_blank_lines_and_chomping() {
        let locale = Locale::from_yaml(
            "en-US",
            "Literal: |\n  one\n\n  two\nStrip: |-\n  one\n\n  two\nFolded: >-\n  one\n\n  two\nNext: done\n",
        );
        assert_eq!(locale.get("Literal"), Some("one\n\ntwo\n"));
        assert_eq!(locale.get("Strip"), Some("one\n\ntwo"));
        assert_eq!(locale.get("Folded"), Some("one\ntwo"));
        assert_eq!(locale.get("Next"), Some("done"));
    }

    #[test]
    fn codes_are_normalized_and_direction_reads_script() {
        assert_eq!(normalize_locale_code(" EN_us "), "en-US");
        assert_eq!(normalize_locale_code("zh-hant-tw"), "zh-Hant-TW");
        assert_eq!(Locale::from_yaml("ID_id", "A: a\n").code, "id-ID");
        assert!(Locale::builtin("ID-id").is_some());
        assert_eq!(nav_label("ID", "Home"), Some("Beranda"));
        // Polish plural rules apply whatever case the code arrived in.
        let pl = Locale::from_yaml("PL", "Votes: '{count} a | {count} b | {count} c'\n");
        assert_eq!(pl.count_or("Votes", "x", 2, "2"), "2 b");
        assert_eq!(locale_direction("az-Arab"), "rtl");
        assert_eq!(locale_direction("ku-Latn"), "ltr");
        assert_eq!(locale_direction("dv"), "rtl");
        assert_eq!(locale_direction(" ps-AF "), "rtl");
        // Extension subtags are lowercase, never region-like, and
        // empty subtags drop out.
        assert_eq!(
            normalize_locale_code("en-US-u-ca-buddhist"),
            "en-US-u-ca-buddhist"
        );
        assert_eq!(normalize_locale_code("x-Private"), "x-private");
        assert_eq!(normalize_locale_code("en--US"), "en-US");
        assert_eq!(fallback_code("EN-us"), None);
        // A numbering-system extension is not a script: Arabic
        // with Latin digits stays RTL, and an explicit script
        // overrides the language default.
        assert_eq!(locale_direction("ar-u-nu-latn"), "rtl");
        assert_eq!(locale_direction("en-u-nu-arab"), "ltr");
        assert_eq!(locale_direction("ur-Deva"), "ltr");
        assert_eq!(locale_direction("iw-IL"), "rtl");
    }

    #[test]
    fn parser_caps_bom_null_and_unterminated_quote() {
        let locale = Locale::from_yaml(
            "id",
            "\u{feff}Home: Beranda\nMissing: ~\nOff: false\nCut: 'never closed",
        )
        .with_fallback(Locale::from_yaml(
            "en-US",
            "Home: Home\nMissing: Here\nOff: On\nCut: Done\n",
        ));
        assert_eq!(locale.t("Home"), "Beranda");
        assert_eq!(locale.t("Missing"), "Here");
        assert_eq!(locale.t("Off"), "On");
        assert_eq!(locale.t("Cut"), "Done");
        // A comment-only value is missing, and double-quoted hex
        // escapes decode instead of rendering as literal text.
        let locale = Locale::from_yaml(
            "id",
            "Note: # just a comment\nMark: \"A\\uFEFFB\\x43\"\nBad: \"\\uZZZZ\"\n",
        )
        .with_fallback(Locale::from_yaml("en-US", "Note: Here\nMark: M\nBad: B\n"));
        assert_eq!(locale.t("Note"), "Here");
        assert_eq!(locale.t("Mark"), "A\u{feff}BC");
        assert_eq!(locale.t("Bad"), "B");
        // Oversized input is no catalog at all, not a partial one.
        let huge = "A: a\n".repeat(MAX_LOCALE_YAML_BYTES / 5 + 1);
        assert!(parse_yaml_messages(&huge).is_empty());
        // Message count is capped.
        let mut many = String::new();
        for n in 0..MAX_LOCALE_MESSAGES + 10 {
            many.push_str(&format!("K{n}: v\n"));
        }
        assert_eq!(parse_yaml_messages(&many).len(), MAX_LOCALE_MESSAGES);
        // A quoted scalar open past the value cap is dropped, and
        // parsing it stays linear instead of rescanning per line.
        let mut open = String::from("A: 'start\n");
        for _ in 0..MAX_LOCALE_VALUE_BYTES {
            open.push_str("  x\n");
        }
        open.push_str("B: done\n");
        let parsed = parse_yaml_messages(&open);
        assert_eq!(parsed.get("A").map(String::as_str), Some(""));
    }

    #[test]
    fn real_locale_files_parse() {
        // Counts and strings from the shipped files (PyYAML-verified).
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../static/locales");
        let read = |code: &str| {
            std::fs::read_to_string(format!("{dir}/{code}.yaml"))
                .unwrap_or_else(|e| panic!("read {code}.yaml: {e}"))
        };
        let en = Locale::from_yaml("en-US", &read("en-US"));
        assert_eq!(en.messages.len(), 4842);
        assert_eq!(
            en.get("Global.Counts.View Count"),
            Some("1 view | {count} views")
        );
        let id = Locale::from_yaml("id", &read("id")).with_fallback(en.clone());
        assert_eq!(id.messages.len(), 1138);
        assert_eq!(id.t("History.History"), "Riwayat");
        assert_eq!(id.t("Locale Name"), "Bahasa Indonesia");
        let de = Locale::from_yaml("de-DE", &read("de-DE"));
        assert_eq!(de.messages.len(), 4842);
        let pl = Locale::from_yaml("pl", &read("pl"));
        assert_eq!(pl.messages.len(), 1824);
        assert_eq!(
            pl.get("Channel.Posts.votes"),
            Some("{votes} g\u{142}os | {votes} g\u{142}osy | {votes} g\u{142}os\u{f3}w")
        );
        // af.yaml stores untranslated keys empty; they must fall back.
        let af = Locale::from_yaml("af", &read("af")).with_fallback(en.clone());
        assert_eq!(af.t("Search Filters.Search Results"), "Search Results");
        // The keys the screens ask for through `tr` live in the
        // English catalog (and Indonesian), not only in the
        // call-site fallback, so other locales can translate them.
        for key in [
            "Global.Download List Failed",
            "Global.Shell Action Failed",
            "Global.Storage Save Failed",
            "Global.Sync Deletion Choice Failed",
            "Global.Tab Session Clear Failed",
            "Global.Tab Session Load Failed",
            "Global.Tab Session Save Failed",
            "Global.Tab Limit Reached",
            "Global.Tray Setting Failed",
            "Global.Skip to main content",
            "Channel.Posts.Poll",
            "Downloads.Log.Hide",
            "External.Media player",
            "Platforms.Other Platforms",
            "Player.Plain Web Unavailable",
            "Twitch Chat.Connected",
            "Video.Player.Cast Empty",
        ] {
            assert!(en.get(key).is_some(), "en-US missing {key}");
            assert!(id.messages.contains_key(key), "id missing {key}");
        }
        // Every AI-completion catalog the shell may fetch parses
        // to a non-trivial catalog under its active code.
        for code in AI_LOCALES {
            assert!(ACTIVE_LOCALES.contains(code), "{code} not active");
            let text = std::fs::read_to_string(format!("{dir}/ai/{code}.yaml"))
                .unwrap_or_else(|e| panic!("read ai/{code}.yaml: {e}"));
            let locale = Locale::from_yaml(code, &text);
            assert!(
                locale.messages.len() > 400,
                "ai/{code}: {}",
                locale.messages.len()
            );
        }
        // Every active locale file parses to a non-trivial catalog
        // with no leftover quote or block-scalar markers as values.
        for code in ACTIVE_LOCALES {
            let locale = Locale::from_yaml(code, &read(code));
            assert!(
                locale.messages.len() > 400,
                "{code}: {}",
                locale.messages.len()
            );
            assert!(
                locale
                    .messages
                    .values()
                    .all(|v| !matches!(v.as_str(), "|" | ">" | "|-" | ">-")),
                "{code} has an unparsed block scalar"
            );
        }
    }
}
