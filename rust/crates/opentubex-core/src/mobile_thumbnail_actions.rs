//! Port of the `mobileThumbnailActions` computed in
//! `src/renderer/components/FtListVideo/FtListVideo.vue`, reduced to the
//! state it reads; `t(key)` labels stay as their keys and each `run`
//! handler becomes a [`Run`] tag. The unit tests below mirror
//! `tests/unit/mobile-thumbnail-actions.test.mjs`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Run {
    OpenBackgroundTab,
    OpenPlaylistPicker,
    ToggleQuickBookmarked,
    MoveVideoUp,
    MoveVideoDown,
    RemoveFromPlaylist,
    ToggleLiveReminder,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub label: String,
    pub short_label: Option<String>,
    pub action_id: Option<&'static str>,
    pub icon: (String, String),
    pub pressed: Option<bool>,
    pub enabled: Option<bool>,
    pub run: Run,
}

#[derive(Clone, Debug)]
pub struct Input {
    pub is_native: bool,
    pub open_new_tabs_in_background: bool,
    pub tabs_enabled: bool,
    pub show_playlists: bool,
    pub is_in_any_playlist: bool,
    pub quick_bookmark_enabled: bool,
    pub quick_bookmark_button_enabled: bool,
    pub quick_bookmark_icon_text: String,
    pub quick_bookmark_playlist_name: String,
    pub quick_bookmark_icon: (String, String),
    pub is_in_quick_bookmark_playlist: bool,
    pub in_user_playlist: bool,
    pub can_move_video_up: bool,
    pub can_move_video_down: bool,
    pub can_remove_from_playlist: bool,
    pub vertical_move_controls: bool,
    pub can_toggle_live_reminder: bool,
    pub live_reminder_active: bool,
    pub live_reminder_loading: bool,
}

fn action(label: &str, short_label: Option<&str>, icon: (&str, &str), run: Run) -> Action {
    Action {
        label: label.into(),
        short_label: short_label.map(str::to_string),
        action_id: None,
        icon: (icon.0.into(), icon.1.into()),
        pressed: None,
        enabled: None,
        run,
    }
}

pub fn mobile_thumbnail_actions(input: &Input) -> Vec<Action> {
    let mut actions = Vec::new();
    // Unless "Open in a New Tab" opens tabs in the background already
    if input.is_native && !input.open_new_tabs_in_background && input.tabs_enabled {
        actions.push(action(
            "Context Menu.Open in a Background Tab",
            Some("Context Menu.Background Tab"),
            ("fas", "clone"),
            Run::OpenBackgroundTab,
        ));
    }
    if input.show_playlists {
        let mut add = action(
            "User Playlists.Add to Playlist",
            Some("User Playlists.Save"),
            (
                "fac",
                if input.is_in_any_playlist {
                    "playlist-check"
                } else {
                    "playlist-add"
                },
            ),
            Run::OpenPlaylistPicker,
        );
        add.action_id = Some("addToPlaylist");
        actions.push(add);
    }
    if input.quick_bookmark_enabled && input.quick_bookmark_button_enabled {
        let mut bookmark = action(
            &input.quick_bookmark_icon_text,
            Some(&input.quick_bookmark_playlist_name),
            (&input.quick_bookmark_icon.0, &input.quick_bookmark_icon.1),
            Run::ToggleQuickBookmarked,
        );
        bookmark.action_id = Some("quickBookmark");
        bookmark.pressed = Some(input.is_in_quick_bookmark_playlist);
        actions.push(bookmark);
    }
    if input.in_user_playlist && input.can_move_video_up {
        actions.push(action(
            "User Playlists.Move Video Up",
            Some("User Playlists.Move Up"),
            (
                "fas",
                if input.vertical_move_controls {
                    "arrow-up"
                } else {
                    "arrow-left"
                },
            ),
            Run::MoveVideoUp,
        ));
    }
    if input.in_user_playlist && input.can_move_video_down {
        actions.push(action(
            "User Playlists.Move Video Down",
            Some("User Playlists.Move Down"),
            (
                "fas",
                if input.vertical_move_controls {
                    "arrow-down"
                } else {
                    "arrow-right"
                },
            ),
            Run::MoveVideoDown,
        ));
    }
    if input.in_user_playlist && input.can_remove_from_playlist {
        let mut remove = action(
            "User Playlists.Remove from Playlist",
            Some("User Playlists.Remove"),
            ("fas", "trash"),
            Run::RemoveFromPlaylist,
        );
        remove.action_id = Some("removeFromPlaylist");
        actions.push(remove);
    }
    if input.can_toggle_live_reminder {
        let mut reminder = action(
            if input.live_reminder_active {
                "Video.Notification on"
            } else {
                "Video.Notify me"
            },
            None,
            ("fas", "calendar-days"),
            Run::ToggleLiveReminder,
        );
        reminder.pressed = Some(input.live_reminder_active);
        reminder.enabled = Some(!input.live_reminder_loading);
        actions.push(reminder);
    }
    actions
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mobile_thumbnail_actions_retain_availability_state_and_handlers() {
        let mut input = Input {
            is_native: true,
            open_new_tabs_in_background: false,
            tabs_enabled: true,
            show_playlists: true,
            is_in_any_playlist: false,
            quick_bookmark_enabled: true,
            quick_bookmark_button_enabled: true,
            quick_bookmark_icon_text: "Bookmark".into(),
            quick_bookmark_playlist_name: "Favorites".into(),
            quick_bookmark_icon: ("far".into(), "bookmark".into()),
            is_in_quick_bookmark_playlist: false,
            in_user_playlist: false,
            can_move_video_up: false,
            can_move_video_down: false,
            can_remove_from_playlist: false,
            vertical_move_controls: true,
            can_toggle_live_reminder: false,
            live_reminder_active: false,
            live_reminder_loading: false,
        };

        let actions = mobile_thumbnail_actions(&input);
        assert_eq!(actions.len(), 3);
        assert_eq!(actions[0].label, "Context Menu.Open in a Background Tab");
        assert_eq!(
            actions
                .iter()
                .map(|a| a.short_label.as_deref())
                .collect::<Vec<_>>(),
            [
                Some("Context Menu.Background Tab"),
                Some("User Playlists.Save"),
                Some("Favorites")
            ]
        );
        assert_eq!(
            actions.iter().map(|a| a.run).collect::<Vec<_>>(),
            [
                Run::OpenBackgroundTab,
                Run::OpenPlaylistPicker,
                Run::ToggleQuickBookmarked
            ]
        );

        input.is_in_quick_bookmark_playlist = true;
        assert_eq!(mobile_thumbnail_actions(&input)[2].pressed, Some(true));

        input.show_playlists = false;
        input.quick_bookmark_button_enabled = false;
        assert_eq!(mobile_thumbnail_actions(&input).len(), 1);

        input.in_user_playlist = true;
        input.can_move_video_up = true;
        input.can_move_video_down = true;
        input.can_remove_from_playlist = true;
        input.can_toggle_live_reminder = true;
        input.live_reminder_loading = true;
        let actions = mobile_thumbnail_actions(&input);
        assert_eq!(actions.len(), 5);
        assert_eq!(actions.last().unwrap().enabled, Some(false));
        assert_eq!(
            actions[..4].iter().map(|a| a.run).collect::<Vec<_>>(),
            [
                Run::OpenBackgroundTab,
                Run::MoveVideoUp,
                Run::MoveVideoDown,
                Run::RemoveFromPlaylist
            ]
        );

        input.tabs_enabled = false;
        let actions = mobile_thumbnail_actions(&input);
        assert_eq!(actions.len(), 4);
        assert!(actions
            .iter()
            .all(|a| a.label != "Context Menu.Open in a Background Tab"));
    }
}
