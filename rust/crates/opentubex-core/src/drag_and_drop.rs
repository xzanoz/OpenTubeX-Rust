//! Port of `src/renderer/helpers/dragAndDrop.js`.
//!
//! Caller boundary: the caller owns the `DragEvent` and the component
//! `emit`. It sets `effectAllowed` and the drag data from
//! [`drag_start`], emits the events named here, and asks
//! [`should_move_dragged_video`] before emitting a move. The
//! `pointerDragging` flag callers add to a dragged video is theirs;
//! the move decision never reads it.

/// A playlist row being dragged or dragged over. A missing id mirrors
/// the original's `null`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DragVideoData<'a> {
    pub video_id: Option<&'a str>,
    pub playlist_item_id: Option<&'a str>,
}

/// What starting a drag sets up: the drag cursor, the payload some
/// browsers require before they drag at all, and the event to emit
/// with the dragged video.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DragStart {
    pub effect_allowed: &'static str,
    pub data_type: &'static str,
    pub data: &'static str,
    pub event: &'static str,
}

pub fn drag_start() -> DragStart {
    DragStart {
        // Use correct drag cursor.
        effect_allowed: "move",
        // Provide a payload for browsers that require drag data.
        data_type: "text/plain",
        data: "_",
        event: "drag-video",
    }
}

/// The event emitted, with the target then the dragged video, when
/// [`should_move_dragged_video`] allows the move.
pub const MOVE_DRAGGED_VIDEO_EVENT: &str = "move-dragged-video";

/// Whether dragging over `video` moves `dragged_video` there: only a
/// different playlist item counts, so hovering the dragged row itself
/// (same video and item) emits nothing, while another copy of the
/// same video in the playlist still does.
pub fn should_move_dragged_video(
    video: DragVideoData<'_>,
    dragged_video: DragVideoData<'_>,
) -> bool {
    video.video_id != dragged_video.video_id
        || video.playlist_item_id != dragged_video.playlist_item_id
}

/// The event emitted when a drag ends, however it ends.
pub const DRAG_VIDEO_END_EVENT: &str = "drag-video-end";

#[cfg(test)]
mod tests {
    use super::*;

    // tests/unit/playlist-touch-drag.test.mjs drives these handlers
    // through usePlaylistDrag: moves emit for other rows, never for
    // the dragged row itself, and every drag ends with drag-video-end.
    #[test]
    fn dragging_over_another_row_moves_and_the_same_row_does_not() {
        let dragged = DragVideoData {
            video_id: Some("video-0"),
            playlist_item_id: Some("item-0"),
        };
        assert!(!should_move_dragged_video(dragged, dragged));
        assert!(should_move_dragged_video(
            DragVideoData {
                video_id: Some("video-1"),
                playlist_item_id: Some("item-1"),
            },
            dragged
        ));
        // Another copy of the same video is a different playlist item
        assert!(should_move_dragged_video(
            DragVideoData {
                video_id: Some("video-0"),
                playlist_item_id: Some("item-9"),
            },
            dragged
        ));
        assert!(should_move_dragged_video(
            DragVideoData {
                video_id: Some("video-9"),
                playlist_item_id: Some("item-0"),
            },
            dragged
        ));
        assert!(!should_move_dragged_video(
            DragVideoData::default(),
            DragVideoData::default()
        ));
    }

    #[test]
    fn a_drag_start_sets_cursor_payload_and_event() {
        assert_eq!(
            drag_start(),
            DragStart {
                effect_allowed: "move",
                data_type: "text/plain",
                data: "_",
                event: "drag-video",
            }
        );
        assert_eq!(MOVE_DRAGGED_VIDEO_EVENT, "move-dragged-video");
        assert_eq!(DRAG_VIDEO_END_EVENT, "drag-video-end");
    }
}
