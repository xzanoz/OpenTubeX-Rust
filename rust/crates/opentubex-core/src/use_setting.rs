//! Port of `src/renderer/composables/useSetting.js`.
//! Caller boundary: Vue `computed`/`toValue` and the Vuex store stay with the
//! caller. It supplies the current key on every read/write (mirroring
//! `toValue(key)` being re-evaluated per access), looks the getter up, and
//! performs the dispatch this module names. Getter/updater naming follows
//! `defaultGetterId`/`defaultUpdaterId` in
//! `src/renderer/store/modules/settings.js`.

/// JS `str.charAt(0).toUpperCase() + str.slice(1)`.
fn capitalize(value: &str) -> String {
    let mut chars = value.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

pub fn setting_getter_id(key: &str) -> String {
    format!("get{}", capitalize(key))
}

pub fn setting_updater_id(key: &str) -> String {
    format!("update{}", capitalize(key))
}

/// The computed's getter: resolve the current key, then read that getter.
/// A missing getter is JS `undefined`, modelled as `None`.
pub fn read_setting<'a, T>(key: &str, lookup: impl FnOnce(&str) -> Option<&'a T>) -> Option<&'a T> {
    lookup(&setting_getter_id(key))
}

/// The computed's setter: the `(action, value)` dispatch for the caller.
pub fn write_setting<T>(key: &str, value: T) -> (String, T) {
    (setting_updater_id(key), value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_capitalize_only_the_first_character() {
        assert_eq!(setting_getter_id("autoplayVideos"), "getAutoplayVideos");
        assert_eq!(setting_updater_id("autoplayVideos"), "updateAutoplayVideos");
        assert_eq!(setting_getter_id("URLValue"), "getURLValue");
        assert_eq!(setting_updater_id("a"), "updateA");
    }

    #[test]
    fn empty_and_non_letter_keys_stay_verbatim() {
        assert_eq!(setting_getter_id(""), "get");
        assert_eq!(setting_updater_id(""), "update");
        assert_eq!(setting_getter_id("1stSetting"), "get1stSetting");
        assert_eq!(setting_getter_id("_private"), "get_private");
    }

    #[test]
    fn unicode_first_character_uppercases_like_js() {
        assert_eq!(setting_getter_id("éclair"), "getÉclair");
        // JS 'ß'.toUpperCase() is "SS".
        assert_eq!(setting_getter_id("ßeta"), "getSSeta");
    }

    #[test]
    fn read_uses_current_key_and_missing_getter_is_none() {
        let lookup = |id: &str| match id {
            "getAutoplayVideos" => Some(&true),
            _ => None,
        };
        assert_eq!(read_setting("autoplayVideos", lookup), Some(&true));
        assert_eq!(read_setting("unknownSetting", lookup), None);
    }

    #[test]
    fn write_names_the_updater_and_passes_value_through() {
        assert_eq!(
            write_setting("volume", 42),
            ("updateVolume".to_string(), 42)
        );
        assert_eq!(write_setting("", "x"), ("update".to_string(), "x"));
    }
}
