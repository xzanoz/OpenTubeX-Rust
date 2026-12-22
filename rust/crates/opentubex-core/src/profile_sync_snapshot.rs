//! Profile sync snapshot, ported from
//! `src/renderer/helpers/profileSyncSnapshot.js`: the parts of a profile
//! that sync writes, as one JSON string to compare. Icons are left out
//! because sync keeps the local one, and the store adds a default icon
//! the datastore lacks. There is no JavaScript unit test for this module
//! (it is only used inside other tests), so the tests below cover the
//! source branches.
//!
//! The caller owns the profile object. It passes the three strings (or
//! `None` for a missing field, JavaScript's `undefined`, which
//! `JSON.stringify` writes as `null` inside an array) and the
//! subscriptions already serialized the way `JSON.stringify` would
//! write them, since their shape belongs to the caller; `None` there is
//! a missing `subscriptions` field and also becomes `null`.

/// The profile fields the snapshot keeps, in the order the JavaScript
/// writes them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ProfileSyncFields<'a> {
    pub name: Option<&'a str>,
    pub bg_color: Option<&'a str>,
    pub text_color: Option<&'a str>,
    /// `JSON.stringify(profile.subscriptions)`, or `None` when the
    /// profile has no subscriptions field.
    pub subscriptions_json: Option<&'a str>,
}

/// `JSON.stringify([name, bgColor, textColor, subscriptions])`.
pub fn profile_sync_snapshot(profile: &ProfileSyncFields) -> String {
    let mut out = String::from("[");
    for (index, field) in [profile.name, profile.bg_color, profile.text_color]
        .into_iter()
        .enumerate()
    {
        if index > 0 {
            out.push(',');
        }
        match field {
            Some(value) => write_json_string(&mut out, value),
            None => out.push_str("null"),
        }
    }
    out.push(',');
    out.push_str(profile.subscriptions_json.unwrap_or("null"));
    out.push(']');
    out
}

/// A JSON string literal as `JSON.stringify` writes it: quotes,
/// backslashes and the named control escapes, other control characters
/// as `\u00XX`, everything else (including non-ASCII) as itself. Lone
/// surrogates, which `JSON.stringify` escapes, cannot occur in a Rust
/// string.
fn write_json_string(out: &mut String, value: &str) {
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", ch as u32));
            }
            ch => out.push(ch),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_the_four_fields_in_order() {
        let profile = ProfileSyncFields {
            name: Some("Main"),
            bg_color: Some("#000"),
            text_color: Some("#fff"),
            subscriptions_json: Some(r#"[{"id":"UC1"}]"#),
        };
        assert_eq!(
            profile_sync_snapshot(&profile),
            r##"["Main","#000","#fff",[{"id":"UC1"}]]"##
        );
    }

    #[test]
    fn missing_fields_become_null() {
        assert_eq!(
            profile_sync_snapshot(&ProfileSyncFields::default()),
            "[null,null,null,null]"
        );
        let profile = ProfileSyncFields {
            name: Some("Main"),
            subscriptions_json: Some("[]"),
            ..Default::default()
        };
        assert_eq!(profile_sync_snapshot(&profile), r#"["Main",null,null,[]]"#);
    }

    #[test]
    fn escapes_like_json_stringify() {
        let profile = ProfileSyncFields {
            name: Some("a\"b\\c\nd\te\u{0001}f é"),
            ..Default::default()
        };
        assert_eq!(
            profile_sync_snapshot(&profile),
            "[\"a\\\"b\\\\c\\nd\\te\\u0001f é\",null,null,null]"
        );
    }
}
