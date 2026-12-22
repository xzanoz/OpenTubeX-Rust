//! Port of `src/renderer/components/FtInputTags/FtInputTags.vue`.
//!
//! Caller boundary: rendering `FtInput`/`FtCheckboxList`, i18n, toasts,
//! the async `findTagInfo` lookup (which may call APIs), `validateTagName`,
//! clearing the input box, and emitting Vue events stay with the caller.
//! This module keeps the pure list logic: how a submitted text is judged,
//! the new list each outcome emits, and the template's display decisions.
//! There is no JS unit test for this component; the tests below follow the
//! source branches. JS `String.trim` also strips some Unicode spaces Rust
//! does not; callers pass text already trimmed the JS way where that
//! matters, and lengths here count UTF-16 code units like JS `.length`.

/// Outcome of submitting a plain (non-channel) tag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlainTagOutcome {
    /// Trimmed input shorter than `minInputLength`: toast, no change.
    TooShort { trimmed: String },
    /// Trimmed input already in the list: toast, no change.
    AlreadyExists { trimmed: String },
    /// Emit `change` with this list, then clear the input.
    Added(Vec<String>),
}

/// `updateTags` for plain tags. The caller owns the `isUpdating` guard and
/// the toasts; `min_input_length` is the prop (default 1).
pub fn add_plain_tag(tag_list: &[String], text: &str, min_input_length: usize) -> PlainTagOutcome {
    let trimmed = text.trim();
    if min_input_length > trimmed.encode_utf16().count() {
        return PlainTagOutcome::TooShort {
            trimmed: trimmed.to_string(),
        };
    }
    if tag_list.iter().any(|tag| tag == trimmed) {
        return PlainTagOutcome::AlreadyExists {
            trimmed: trimmed.to_string(),
        };
    }
    let mut new_list = tag_list.to_vec();
    new_list.push(trimmed.to_string());
    PlainTagOutcome::Added(new_list)
}

/// One channel tag, as built by `updateChannelTags`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChannelTag {
    pub name: String,
    pub preferred_name: String,
    pub icon: String,
    pub icon_href: Option<String>,
}

/// What `updateChannelTags` decides before the async lookup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChannelTagPlan {
    /// `validateTagName` rejected the name: emit `invalid-name`.
    InvalidName { name: String },
    /// Name already in the list: emit `already-exists`, clear the input.
    AlreadyExists { name: String },
    /// Caller runs `findTagInfo(name)`; on error emit `error-find-tag-info`,
    /// otherwise emit `change` with the tag appended, then clear the input.
    Lookup { name: String },
}

/// The name extracted from submitted channel text: the segment after the
/// last `/`, trimmed. Text without `/` is used whole.
pub fn channel_tag_name(text: &str) -> &str {
    text.rsplit('/').next().unwrap_or(text).trim()
}

pub fn plan_channel_tag(
    tag_list: &[ChannelTag],
    text: &str,
    validate_tag_name: impl Fn(&str) -> bool,
) -> ChannelTagPlan {
    let name = channel_tag_name(text);
    if !validate_tag_name(name) {
        return ChannelTagPlan::InvalidName {
            name: name.to_string(),
        };
    }
    if tag_list.iter().any(|tag| tag.name == name) {
        ChannelTagPlan::AlreadyExists {
            name: name.to_string(),
        }
    } else {
        ChannelTagPlan::Lookup {
            name: name.to_string(),
        }
    }
}

/// The `change` payload after a successful `findTagInfo`: the found fields
/// appended under the extracted name. `err` in the JS result means the
/// caller emits `error-find-tag-info` instead and never calls this.
pub fn append_channel_tag(
    tag_list: &[ChannelTag],
    name: &str,
    preferred_name: &str,
    icon: &str,
    icon_href: Option<&str>,
) -> Vec<ChannelTag> {
    let mut new_list = tag_list.to_vec();
    new_list.push(ChannelTag {
        name: name.to_string(),
        preferred_name: preferred_name.to_string(),
        icon: icon.to_string(),
        icon_href: icon_href.map(str::to_string),
    });
    new_list
}

/// `removeTag` for plain tags: removes the first exact match of the trimmed
/// tag, or `None` when absent (no emit).
pub fn remove_plain_tag(tag_list: &[String], tag: &str) -> Option<Vec<String>> {
    let tag_name = tag.trim();
    let index = tag_list.iter().position(|item| item == tag_name)?;
    let mut new_list = tag_list.to_vec();
    new_list.remove(index);
    Some(new_list)
}

/// `removeChannelTag`: removes every tag with the given name, or `None`
/// when no tag has it (no emit).
pub fn remove_channel_tag(tag_list: &[ChannelTag], name: &str) -> Option<Vec<ChannelTag>> {
    if !tag_list.iter().any(|tag| tag.name == name) {
        return None;
    }
    Some(
        tag_list
            .iter()
            .filter(|tag| tag.name != name)
            .cloned()
            .collect(),
    )
}

/// Template decisions for the tag input row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TagInputView {
    /// `FtInput` shown when `addable`; otherwise the tooltip paragraph.
    pub show_input: bool,
    /// The input is disabled while the component is disabled or updating.
    pub input_disabled: bool,
    /// Input icon: users for channel tags, hashtag otherwise.
    pub icon: [&'static str; 2],
    /// The show/hide checkbox list appears once the list is non-empty.
    pub show_toggle: bool,
    /// Its model value: `['show']` when tags are shown, else empty.
    pub toggle_checked: bool,
    /// The tag box renders when `showTags`.
    pub show_tag_box: bool,
    /// Each tag's remove button renders unless disabled.
    pub show_remove_buttons: bool,
}

pub fn tag_input_view(
    addable: bool,
    disabled: bool,
    is_updating: bool,
    are_channel_tags: bool,
    tag_count: usize,
    show_tags: bool,
) -> TagInputView {
    TagInputView {
        show_input: addable,
        input_disabled: disabled || is_updating,
        icon: if are_channel_tags {
            ["fas", "users"]
        } else {
            ["fas", "hashtag"]
        },
        show_toggle: tag_count >= 1,
        toggle_checked: show_tags,
        show_tag_box: show_tags,
        show_remove_buttons: !disabled,
    }
}

/// Display name of a channel tag: `preferredName` when non-empty, else the
/// name. The same fallback feeds the icon link's `data-tab-title`.
pub fn channel_tag_display_name(tag: &ChannelTag) -> &str {
    if tag.preferred_name.is_empty() {
        &tag.name
    } else {
        &tag.preferred_name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    fn channel(name: &str) -> ChannelTag {
        ChannelTag {
            name: name.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn plain_tag_is_trimmed_and_appended() {
        assert_eq!(
            add_plain_tag(&strings(&["a"]), "  b  ", 1),
            PlainTagOutcome::Added(strings(&["a", "b"]))
        );
    }

    #[test]
    fn plain_tag_too_short_uses_trimmed_length() {
        assert_eq!(
            add_plain_tag(&[], "  ab ", 3),
            PlainTagOutcome::TooShort {
                trimmed: "ab".to_string()
            }
        );
        // Exactly the minimum passes.
        assert_eq!(
            add_plain_tag(&[], "abc", 3),
            PlainTagOutcome::Added(strings(&["abc"]))
        );
        // JS length counts UTF-16 units: one astral char is length 2.
        assert_eq!(
            add_plain_tag(&[], "\u{1F600}", 3),
            PlainTagOutcome::TooShort {
                trimmed: "\u{1F600}".to_string()
            }
        );
    }

    #[test]
    fn plain_tag_duplicate_is_rejected_after_trim() {
        assert_eq!(
            add_plain_tag(&strings(&["news"]), " news ", 1),
            PlainTagOutcome::AlreadyExists {
                trimmed: "news".to_string()
            }
        );
    }

    #[test]
    fn channel_name_is_segment_after_last_slash() {
        assert_eq!(channel_tag_name("https://example.com/@chan"), "@chan");
        assert_eq!(channel_tag_name("  plain  "), "plain");
        assert_eq!(channel_tag_name("a/b/ c "), "c");
        assert_eq!(channel_tag_name("trailing/"), "");
    }

    #[test]
    fn channel_plan_branches() {
        let list = vec![channel("known")];
        assert_eq!(
            plan_channel_tag(&list, "x/bad", |_| false),
            ChannelTagPlan::InvalidName {
                name: "bad".to_string()
            }
        );
        assert_eq!(
            plan_channel_tag(&list, "x/known", |_| true),
            ChannelTagPlan::AlreadyExists {
                name: "known".to_string()
            }
        );
        assert_eq!(
            plan_channel_tag(&list, "x/new", |_| true),
            ChannelTagPlan::Lookup {
                name: "new".to_string()
            }
        );
    }

    #[test]
    fn append_channel_tag_keeps_found_fields() {
        let list = append_channel_tag(&[channel("a")], "b", "Bee", "icon.png", Some("/channel/b"));
        assert_eq!(list.len(), 2);
        assert_eq!(list[1].preferred_name, "Bee");
        assert_eq!(list[1].icon_href.as_deref(), Some("/channel/b"));
        let list = append_channel_tag(&[], "b", "", "", None);
        assert_eq!(list[0].icon_href, None);
    }

    #[test]
    fn remove_plain_tag_removes_first_match_only() {
        assert_eq!(
            remove_plain_tag(&strings(&["a", "b", "a"]), " a "),
            Some(strings(&["b", "a"]))
        );
        assert_eq!(remove_plain_tag(&strings(&["a"]), "missing"), None);
    }

    #[test]
    fn remove_channel_tag_removes_every_match() {
        let list = vec![channel("a"), channel("b"), channel("a")];
        assert_eq!(remove_channel_tag(&list, "a"), Some(vec![channel("b")]));
        assert_eq!(remove_channel_tag(&list, "missing"), None);
    }

    #[test]
    fn input_view_decisions() {
        let view = tag_input_view(true, false, false, true, 0, true);
        assert!(view.show_input);
        assert!(!view.input_disabled);
        assert_eq!(view.icon, ["fas", "users"]);
        assert!(!view.show_toggle);
        assert!(view.toggle_checked);
        assert!(view.show_tag_box);
        assert!(view.show_remove_buttons);

        let view = tag_input_view(false, true, false, false, 2, false);
        assert!(!view.show_input);
        assert!(view.input_disabled);
        assert_eq!(view.icon, ["fas", "hashtag"]);
        assert!(view.show_toggle);
        assert!(!view.toggle_checked);
        assert!(!view.show_tag_box);
        assert!(!view.show_remove_buttons);

        // Updating alone disables the input.
        assert!(tag_input_view(true, false, true, false, 0, true).input_disabled);
    }

    #[test]
    fn display_name_prefers_preferred_name() {
        let mut tag = channel("raw");
        assert_eq!(channel_tag_display_name(&tag), "raw");
        tag.preferred_name = "Pretty".to_string();
        assert_eq!(channel_tag_display_name(&tag), "Pretty");
    }
}
