//! Port of `src/main/settings.js` (pure logic).
//!
//! Caller boundary: reading the settings store, building the
//! defaults with `createDefaultSettings`, cloning a default
//! (`structuredClone`), and normalizing a Yattee server URL stay
//! with the caller; this module owns which value wins and which
//! API server the configuration names. The Electron renderer
//! always supports the local API. There is no JavaScript unit test
//! for this module; the tests below follow the source branches.

/// The options the defaults are built with:
/// `{ supportsLocalApi: true, isElectron: true }`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DefaultSettingsOptions {
    pub supports_local_api: bool,
    pub is_electron: bool,
}

pub fn default_settings_options() -> DefaultSettingsOptions {
    DefaultSettingsOptions {
        supports_local_api: true,
        is_electron: true,
    }
}

/// `settingDefault`: the default for a key the defaults own
/// (`Object.hasOwn`), or `None` for a setting without a default.
/// The caller clones the value before handing it out.
pub fn setting_default<'a, T>(defaults: &'a [(&str, T)], key: &str) -> Option<&'a T> {
    defaults
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, value)| value)
}

/// `settingValue`: a saved document's value, or the default while
/// it was never saved or holds no value (`doc?.value ?? default`).
/// A saved falsy value such as `false`, `0`, or `""` is kept; only
/// a missing (`null`/`undefined`) value falls back.
pub fn setting_value<T>(saved: Option<T>, default: Option<T>) -> Option<T> {
    saved.or(default)
}

/// `readSettings`: the values paired back with their keys, in key
/// order. A repeated key keeps its first position and takes the
/// last value, as `Object.fromEntries` does.
pub fn read_settings<T>(keys: &[&str], values: Vec<Option<T>>) -> Vec<(String, Option<T>)> {
    let mut paired: Vec<(String, Option<T>)> = Vec::new();
    for (key, value) in keys.iter().zip(values) {
        if let Some((_, kept)) = paired.iter_mut().find(|(name, _)| name == key) {
            *kept = value;
        } else {
            paired.push((key.to_string(), value));
        }
    }
    paired
}

/// Which configured API server `getConfiguredApiServerUrl` returns.
/// The user may run it on a private network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiServerSource {
    /// `normalizeYatteeServerUrl(yatteeServerUrl)`.
    Yattee,
    /// `defaultInvidiousInstance`, as saved.
    DefaultInvidiousInstance,
}

pub fn api_server_source(backend_preference: Option<&str>) -> ApiServerSource {
    if backend_preference == Some("yattee") {
        ApiServerSource::Yattee
    } else {
        ApiServerSource::DefaultInvidiousInstance
    }
}

/// `getConfiguredApiServerUrl` over already-read settings: the
/// normalized Yattee URL only while the backend preference is
/// exactly `yattee`, otherwise the default Invidious instance.
pub fn configured_api_server_url(
    backend_preference: Option<&str>,
    yattee_server_url: Option<&str>,
    default_invidious_instance: Option<&str>,
    normalize_yattee_server_url: impl FnOnce(Option<&str>) -> Option<String>,
) -> Option<String> {
    match api_server_source(backend_preference) {
        ApiServerSource::Yattee => normalize_yattee_server_url(yattee_server_url),
        ApiServerSource::DefaultInvidiousInstance => default_invidious_instance.map(str::to_string),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn electron_defaults_support_the_local_api() {
        let options = default_settings_options();
        assert!(options.supports_local_api);
        assert!(options.is_electron);
    }

    #[test]
    fn default_exists_only_for_owned_keys() {
        let defaults = [("backendPreference", "invidious"), ("volume", "1")];
        assert_eq!(setting_default(&defaults, "volume"), Some(&"1"));
        assert_eq!(setting_default(&defaults, "missing"), None);
        assert_eq!(setting_default(&defaults, ""), None);
    }

    #[test]
    fn saved_falsy_values_win_over_the_default() {
        assert_eq!(setting_value(Some(false), Some(true)), Some(false));
        assert_eq!(setting_value(Some(0), Some(1)), Some(0));
        assert_eq!(setting_value(Some(""), Some("fallback")), Some(""));
        assert_eq!(setting_value(None::<i32>, Some(1)), Some(1));
        assert_eq!(setting_value(None::<i32>, None), None);
    }

    #[test]
    fn read_settings_pairs_in_order_and_dedupes_keys() {
        let paired = read_settings(&["volume", "muted", "volume"], vec![Some(1), None, Some(2)]);
        assert_eq!(
            paired,
            [("volume".to_string(), Some(2)), ("muted".to_string(), None),]
        );
    }

    #[test]
    fn yattee_url_is_used_only_for_the_yattee_preference() {
        let normalize = |url: Option<&str>| url.map(|value| format!("{value}/"));
        assert_eq!(
            configured_api_server_url(
                Some("yattee"),
                Some("https://yattee.example"),
                Some("https://invidious.example"),
                normalize,
            ),
            Some("https://yattee.example/".to_string())
        );
        assert_eq!(
            configured_api_server_url(
                Some("invidious"),
                Some("https://yattee.example"),
                Some("https://invidious.example"),
                normalize,
            ),
            Some("https://invidious.example".to_string())
        );
        assert_eq!(configured_api_server_url(None, None, None, normalize), None);
        assert_eq!(
            api_server_source(Some("Yattee")),
            ApiServerSource::DefaultInvidiousInstance
        );
    }
}
