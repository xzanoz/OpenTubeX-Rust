//! Port of `src/renderer/views/TimestampNotes/TimestampNotes.vue`.
//!
//! Caller boundary: Vue reactivity, the store, grouping/formatting helpers,
//! clipboard, file picker, Obsidian links, and toasts stay with the caller.
//! This module holds the filter values and the expansion, selection,
//! routing, deletion, and export decisions the view makes from plain data.

pub const TYPE_VALUES: &[&str] = &["all", "notes", "markers"];
pub const SORT_VALUES: &[&str] = &["newest", "oldest", "title"];
pub const DEFAULT_TYPE_FILTER: &str = "all";
pub const DEFAULT_SORT_ORDER: &str = "newest";
pub const SETTINGS_SECTION: &str = "player-viewing";
pub const MARKDOWN_MIME_TYPE: &str = "text/markdown";
pub const MARKDOWN_EXTENSION: &str = ".md";
pub const EXPORT_PICKER_ID: &str = "timestamp-notes-export";

pub fn is_searching(query: &str) -> bool {
    !query.trim().is_empty()
}

/// Videos start collapsed, and expanded while searching to show the
/// matching notes. `in_collapsed_search_keys` / `in_expanded_keys` are the
/// caller's set memberships for the group key.
pub fn is_expanded(
    searching: bool,
    in_collapsed_search_keys: bool,
    in_expanded_keys: bool,
) -> bool {
    if searching {
        !in_collapsed_search_keys
    } else {
        in_expanded_keys
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupSelection {
    All,
    Some,
    None,
}

impl GroupSelection {
    pub fn as_str(self) -> &'static str {
        match self {
            GroupSelection::All => "all",
            GroupSelection::Some => "some",
            GroupSelection::None => "none",
        }
    }
}

/// A group with no notes reports `none`, like the original's count check.
pub fn group_selection(selected_count: usize, group_note_count: usize) -> GroupSelection {
    if selected_count == 0 {
        GroupSelection::None
    } else if selected_count == group_note_count {
        GroupSelection::All
    } else {
        GroupSelection::Some
    }
}

/// Only shown notes can be selected, so a search narrows the actions.
pub fn all_selected(shown_count: usize, selected_shown_count: usize) -> bool {
    shown_count > 0 && selected_shown_count == shown_count
}

/// `setSelected`: adds or removes the changed ids, keeping the existing
/// order and appending new ids in the order they were changed.
pub fn set_selected(selected: &[&str], changed: &[&str], select: bool) -> Vec<String> {
    let mut ids: Vec<String> = selected.iter().map(|id| id.to_string()).collect();
    for id in changed {
        if select {
            if !ids.iter().any(|existing| existing == id) {
                ids.push(id.to_string());
            }
        } else {
            ids.retain(|existing| existing != id);
        }
    }
    ids
}

/// Deleted notes leave the selection, also when another device or window
/// deleted them.
pub fn prune_selected(selected: &[&str], existing: &[&str]) -> Vec<String> {
    selected
        .iter()
        .filter(|id| existing.contains(id))
        .map(|id| id.to_string())
        .collect()
}

/// Selection action ids in order; Obsidian is Electron-only.
pub fn selection_action_ids(is_electron: bool) -> Vec<&'static str> {
    let mut ids = vec!["copy", "save"];
    if is_electron {
        ids.push("obsidian");
    }
    ids.push("delete");
    ids
}

pub fn group_title<'a>(title: &'a str, video_id: &'a str) -> &'a str {
    if title.is_empty() {
        video_id
    } else {
        title
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VideoRoute {
    Watch(String),
    ExternalMedia(String),
}

/// External groups open through the external-media page with their URL.
pub fn video_route(video_id: &str, external_url: &str) -> VideoRoute {
    if external_url.is_empty() {
        VideoRoute::Watch(format!("/watch/{video_id}"))
    } else {
        VideoRoute::ExternalMedia(external_url.to_string())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThumbnailSource {
    Hidden,
    External,
    MediumVideo,
}

/// Which thumbnail the view asks for; the caller resolves the actual URL.
pub fn thumbnail_source(thumbnail_preference: &str, external_url: &str) -> ThumbnailSource {
    if thumbnail_preference == "hidden" {
        ThumbnailSource::Hidden
    } else if !external_url.is_empty() {
        ThumbnailSource::External
    } else {
        ThumbnailSource::MediumVideo
    }
}

/// An external group's thumbnail, kept only when present.
pub fn external_thumbnail(thumbnail: &str) -> Option<&str> {
    (!thumbnail.is_empty()).then_some(thumbnail)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeleteAction {
    Nothing,
    DeleteNow,
    Prompt,
}

/// One note deletes at once; several ask first.
pub fn confirm_delete_action(deleted_count: usize) -> DeleteAction {
    match deleted_count {
        0 => DeleteAction::Nothing,
        1 => DeleteAction::DeleteNow,
        _ => DeleteAction::Prompt,
    }
}

/// The delete prompt only deletes on its `delete` option.
pub fn delete_prompt_confirmed(option: &str) -> bool {
    option == "delete"
}

/// Splits saved note ids into the removed ones and the ones that stay, in
/// saved order, for the undo toast.
pub fn partition_deleted(saved_ids: &[&str], deleted_ids: &[&str]) -> (Vec<String>, Vec<String>) {
    let mut removed = Vec::new();
    let mut kept = Vec::new();
    for id in saved_ids {
        if deleted_ids.contains(id) {
            removed.push(id.to_string());
        } else {
            kept.push(id.to_string());
        }
    }
    (removed, kept)
}

/// Undo restores removed notes after the current ones; notes restored
/// meanwhile, such as by sync, stay as they are.
pub fn undo_restore_ids(current_ids: &[&str], removed_ids: &[&str]) -> Vec<String> {
    let mut ids: Vec<String> = current_ids.iter().map(|id| id.to_string()).collect();
    for id in removed_ids {
        if !current_ids.contains(id) {
            ids.push(id.to_string());
        }
    }
    ids
}

/// One exported group takes its Obsidian note name; several take the dated
/// export name. `date` is the caller's ISO date (`YYYY-MM-DD`).
pub fn export_file_name(single_group_name: Option<&str>, date: &str) -> String {
    match single_group_name {
        Some(name) => format!("{name}.md"),
        None => format!("opentubex-notes-{date}.md"),
    }
}

/// Adding to Obsidian needs a vault name, no save in flight, and at least
/// one exported group; an empty export just closes the prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObsidianAction {
    Ignore,
    ClosePrompt,
    Send,
}

pub fn obsidian_action(busy: bool, vault_name: &str, exported_groups: usize) -> ObsidianAction {
    if busy || vault_name.trim().is_empty() {
        ObsidianAction::Ignore
    } else if exported_groups == 0 {
        ObsidianAction::ClosePrompt
    } else {
        ObsidianAction::Send
    }
}

/// After a failed Obsidian send, the notes already sent leave the
/// selection so trying again does not append them twice.
pub fn selection_after_obsidian_failure(selected: &[&str], sent: &[&str]) -> Vec<String> {
    set_selected(selected, sent, false)
}

/// Whether the editor closes after a save: only when it still shows the
/// note that was saved.
pub fn editor_closes_after_save(edited_note_id: Option<&str>, saved_note_id: &str) -> bool {
    edited_note_id == Some(saved_note_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expansion_flips_while_searching() {
        assert!(is_searching("  intro "));
        assert!(!is_searching("   "));
        assert!(is_expanded(false, false, true));
        assert!(!is_expanded(false, true, false));
        assert!(is_expanded(true, false, false));
        assert!(!is_expanded(true, true, true));
    }

    #[test]
    fn group_selection_reports_all_some_none() {
        assert_eq!(group_selection(0, 3), GroupSelection::None);
        assert_eq!(group_selection(3, 3), GroupSelection::All);
        assert_eq!(group_selection(1, 3), GroupSelection::Some);
        assert_eq!(group_selection(0, 0).as_str(), "none");
        assert!(all_selected(2, 2));
        assert!(!all_selected(0, 0));
        assert!(!all_selected(3, 2));
    }

    #[test]
    fn selection_adds_removes_and_prunes() {
        assert_eq!(set_selected(&["a"], &["b", "a"], true), ["a", "b"]);
        assert_eq!(set_selected(&["a", "b"], &["a"], false), ["b"]);
        assert_eq!(prune_selected(&["a", "gone", "b"], &["a", "b"]), ["a", "b"]);
        assert_eq!(
            selection_after_obsidian_failure(&["a", "b", "c"], &["a", "b"]),
            ["c"]
        );
    }

    #[test]
    fn actions_and_routes_follow_the_view() {
        assert_eq!(
            selection_action_ids(true),
            ["copy", "save", "obsidian", "delete"]
        );
        assert_eq!(selection_action_ids(false), ["copy", "save", "delete"]);
        assert_eq!(group_title("", "abc"), "abc");
        assert_eq!(group_title("Title", "abc"), "Title");
        assert_eq!(
            video_route("abc", ""),
            VideoRoute::Watch("/watch/abc".to_string())
        );
        assert_eq!(
            video_route("abc", "https://example.com/v"),
            VideoRoute::ExternalMedia("https://example.com/v".to_string())
        );
    }

    #[test]
    fn thumbnails_pick_their_source() {
        assert_eq!(
            thumbnail_source("hidden", "https://example.com"),
            ThumbnailSource::Hidden
        );
        assert_eq!(
            thumbnail_source("medium", "https://example.com"),
            ThumbnailSource::External
        );
        assert_eq!(thumbnail_source("medium", ""), ThumbnailSource::MediumVideo);
        assert_eq!(external_thumbnail(""), None);
        assert_eq!(external_thumbnail("img"), Some("img"));
    }

    #[test]
    fn deletion_prompts_only_for_several() {
        assert_eq!(confirm_delete_action(0), DeleteAction::Nothing);
        assert_eq!(confirm_delete_action(1), DeleteAction::DeleteNow);
        assert_eq!(confirm_delete_action(4), DeleteAction::Prompt);
        assert!(delete_prompt_confirmed("delete"));
        assert!(!delete_prompt_confirmed("cancel"));
        let (removed, kept) = partition_deleted(&["a", "b", "c"], &["b"]);
        assert_eq!(removed, ["b"]);
        assert_eq!(kept, ["a", "c"]);
        assert_eq!(undo_restore_ids(&["a", "c"], &["b"]), ["a", "c", "b"]);
        assert_eq!(undo_restore_ids(&["a", "b", "c"], &["b"]), ["a", "b", "c"]);
    }

    #[test]
    fn export_names_and_obsidian_gates() {
        assert_eq!(
            export_file_name(Some("My Video"), "2026-12-23"),
            "My Video.md"
        );
        assert_eq!(
            export_file_name(None, "2026-12-23"),
            "opentubex-notes-2026-12-23.md"
        );
        assert_eq!(obsidian_action(true, "Vault", 1), ObsidianAction::Ignore);
        assert_eq!(obsidian_action(false, "  ", 1), ObsidianAction::Ignore);
        assert_eq!(
            obsidian_action(false, "Vault", 0),
            ObsidianAction::ClosePrompt
        );
        assert_eq!(obsidian_action(false, "Vault", 2), ObsidianAction::Send);
        assert!(editor_closes_after_save(Some("a"), "a"));
        assert!(!editor_closes_after_save(Some("b"), "a"));
        assert!(!editor_closes_after_save(None, "a"));
    }
}
