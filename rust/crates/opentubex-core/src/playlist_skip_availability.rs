//! Port of `getPlaylistSkipAvailability` from
//! `src/renderer/helpers/playlists.js`.
//! Tests mirror `tests/unit/playlist-skip-availability.test.mjs`.

#[derive(Debug, PartialEq, Eq)]
pub struct PlaylistSkipAvailability {
    pub can_play_next: bool,
    pub can_play_previous: bool,
}

/// `previous_video_source_index` defaults to `current_index` in JS; pass it
/// explicitly here (the deleted-current-video case passes the source index).
pub fn get_playlist_skip_availability(
    item_count: i64,
    current_index: i64,
    loop_enabled: bool,
    previous_video_source_index: i64,
) -> PlaylistSkipAvailability {
    if item_count == 0 {
        return PlaylistSkipAvailability {
            can_play_next: false,
            can_play_previous: false,
        };
    }

    // A video that isn't part of the playlist plays the first video next
    // and the last one previously.
    if loop_enabled || current_index == -1 {
        return PlaylistSkipAvailability {
            can_play_next: true,
            can_play_previous: true,
        };
    }

    PlaylistSkipAvailability {
        can_play_next: current_index < item_count - 1,
        can_play_previous: previous_video_source_index > 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn availability(
        item_count: i64,
        current_index: i64,
        loop_enabled: bool,
    ) -> PlaylistSkipAvailability {
        get_playlist_skip_availability(item_count, current_index, loop_enabled, current_index)
    }

    #[test]
    fn hides_the_previous_button_on_the_first_video_and_the_next_on_the_last() {
        assert_eq!(
            availability(3, 0, false),
            PlaylistSkipAvailability {
                can_play_next: true,
                can_play_previous: false
            }
        );
        assert_eq!(
            availability(3, 1, false),
            PlaylistSkipAvailability {
                can_play_next: true,
                can_play_previous: true
            }
        );
        assert_eq!(
            availability(3, 2, false),
            PlaylistSkipAvailability {
                can_play_next: false,
                can_play_previous: true
            }
        );
    }

    #[test]
    fn keeps_both_buttons_when_loop_wraps_the_playlist_around() {
        for current_index in [0, 2] {
            assert_eq!(
                availability(3, current_index, true),
                PlaylistSkipAvailability {
                    can_play_next: true,
                    can_play_previous: true
                },
                "loop should allow skipping in both directions at index {current_index}"
            );
        }

        // A single video playlist only has itself to loop back to.
        assert_eq!(
            availability(1, 0, true),
            PlaylistSkipAvailability {
                can_play_next: true,
                can_play_previous: true
            }
        );
        assert_eq!(
            availability(1, 0, false),
            PlaylistSkipAvailability {
                can_play_next: false,
                can_play_previous: false
            }
        );
    }

    #[test]
    fn keeps_both_buttons_for_videos_that_are_not_part_of_the_playlist() {
        assert_eq!(
            availability(3, -1, false),
            PlaylistSkipAvailability {
                can_play_next: true,
                can_play_previous: true
            }
        );
    }

    #[test]
    fn offers_the_previous_video_that_took_the_place_of_a_deleted_current_video() {
        // The deleted video was the second one, so the first one is shown
        // as the current one.
        assert_eq!(
            get_playlist_skip_availability(3, 0, false, 1),
            PlaylistSkipAvailability {
                can_play_next: true,
                can_play_previous: true
            }
        );
    }
}
