//! "Open on device" tab menu, ported from `getTabDeviceMenuItem` in
//! `src/renderer/helpers/tab-device-menu.js`. Tests mirror
//! `tests/unit/tab-device-menu.test.mjs`.
//!
//! The caller supplies the store getters (sync enabled/live, devices, each
//! tab's watch timestamp read at send time), the device icons, the
//! translation of [`LABEL_KEY`] and the sent message, and performs the
//! dispatch; this module decides whether the menu exists, what each send
//! carries, and which toasts the outcome produces, in order.

pub const LABEL_KEY: &str = "Settings.Sync Settings.Open On Device";
pub const MENU_ICON: [&str; 2] = ["fas", "devices"];
pub const ERROR_ICON: [&str; 2] = ["fas", "circle-exclamation"];

#[derive(Debug, Clone, PartialEq)]
pub struct TabInput {
    pub id: Option<String>,
    pub full_path: Option<String>,
    pub title: Option<String>,
    pub content_title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub platform: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuVideo {
    pub tab_id: Option<String>,
    pub video_id: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceMenu {
    pub enabled: bool,
    pub videos: Vec<MenuVideo>,
    pub devices: Vec<Device>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SendRequest {
    pub recipient: String,
    pub video_id: String,
    pub title: String,
    pub position: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    pub message: String,
    pub icon: [&'static str; 2],
}

/// The video id of a `/watch/<11 chars>` path, as the JS regular expression
/// `/^\/watch\/([A-Za-z0-9_-]{11})(?:[?#]|$)/` captures it.
fn watch_video_id(full_path: &str) -> Option<&str> {
    let rest = full_path.strip_prefix("/watch/")?;
    let (id, tail) = rest.split_at_checked(11)?;
    if !id
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    {
        return None;
    }
    if tail.is_empty() || tail.starts_with('?') || tail.starts_with('#') {
        Some(id)
    } else {
        None
    }
}

pub fn get_tab_device_menu(
    sync_enabled: bool,
    sync_live_supported: bool,
    tabs: &[TabInput],
    devices: &[Device],
) -> Option<DeviceMenu> {
    if !sync_enabled || !sync_live_supported || tabs.is_empty() {
        return None;
    }
    let mut videos = Vec::with_capacity(tabs.len());
    for tab in tabs {
        let video_id = tab.full_path.as_deref().and_then(watch_video_id)?;
        // `contentTitle || title || fullPath || ''`: empty strings fall through.
        let title = [&tab.content_title, &tab.title, &tab.full_path]
            .into_iter()
            .flatten()
            .find(|value| !value.is_empty())
            .cloned()
            .unwrap_or_default();
        videos.push(MenuVideo {
            tab_id: tab.id.clone(),
            video_id: video_id.to_string(),
            title,
        });
    }
    Some(DeviceMenu {
        enabled: !devices.is_empty(),
        videos,
        devices: devices.to_vec(),
    })
}

/// One dispatch per video; `positions` holds each tab's watch timestamp as
/// read when sending, `None` where the store has none (sent as 0).
pub fn send_requests(
    recipient: &str,
    videos: &[MenuVideo],
    positions: &[Option<f64>],
) -> Vec<SendRequest> {
    videos
        .iter()
        .enumerate()
        .map(|(index, video)| SendRequest {
            recipient: recipient.to_string(),
            video_id: video.video_id.clone(),
            title: video.title.clone(),
            position: positions.get(index).copied().flatten().unwrap_or(0.0),
        })
        .collect()
}

/// The toasts a finished send produces: one error toast per failed video in
/// send order, then, if any video was sent, the success toast.
/// `sent_message` is the caller's translation of
/// `Settings.Sync Settings.Video Sent`.
pub fn send_toasts(
    videos: &[MenuVideo],
    results: &[Result<(), String>],
    sent_message: &str,
) -> Vec<Toast> {
    let mut toasts = Vec::new();
    let mut sent_titles = Vec::new();
    for (video, result) in videos.iter().zip(results) {
        match result {
            Ok(()) => sent_titles.push(video.title.as_str()),
            Err(error) => toasts.push(Toast {
                message: if videos.len() > 1 {
                    format!("{}: {error}", video.title)
                } else {
                    error.clone()
                },
                icon: ERROR_ICON,
            }),
        }
    }
    if !sent_titles.is_empty() {
        toasts.push(Toast {
            message: if videos.len() > 1 {
                format!(
                    "{sent_message} ({}/{}): {}",
                    sent_titles.len(),
                    videos.len(),
                    sent_titles.join(", ")
                )
            } else {
                sent_message.to_string()
            },
            icon: MENU_ICON,
        });
    }
    toasts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(full_path: &str, title: &str, content_title: Option<&str>) -> TabInput {
        TabInput {
            id: None,
            full_path: Some(full_path.to_string()),
            title: Some(title.to_string()),
            content_title: content_title.map(str::to_string),
        }
    }

    fn laptop() -> Vec<Device> {
        vec![Device {
            id: "laptop".to_string(),
            name: "Laptop".to_string(),
            platform: "linux".to_string(),
        }]
    }

    #[test]
    fn device_menu_requires_live_sync() {
        let video = tab(
            "/watch/jNQXAC9IVRw?timestamp=12",
            "Video",
            Some("Video title"),
        );
        assert_eq!(
            get_tab_device_menu(true, false, &[video.clone()], &laptop()),
            None
        );
        assert_eq!(
            get_tab_device_menu(false, true, &[video.clone()], &laptop()),
            None
        );
        assert_eq!(get_tab_device_menu(true, true, &[], &laptop()), None);
        // A tab that is not a video page removes the whole menu.
        let other = tab("/subscriptions", "Feed", None);
        assert_eq!(
            get_tab_device_menu(true, true, &[video, other], &laptop()),
            None
        );
    }

    #[test]
    fn sends_every_selected_video_with_its_title_to_the_chosen_device() {
        let menu = get_tab_device_menu(
            true,
            true,
            &[
                tab(
                    "/watch/jNQXAC9IVRw?timestamp=12",
                    "Video",
                    Some("Video title"),
                ),
                tab("/watch/aqz-KE-bpKQ", "Second video", None),
            ],
            &laptop(),
        )
        .unwrap();
        assert!(menu.enabled);
        assert_eq!(menu.devices[0].name, "Laptop");
        assert_eq!(
            send_requests("laptop", &menu.videos, &[None, None]),
            vec![
                SendRequest {
                    recipient: "laptop".to_string(),
                    video_id: "jNQXAC9IVRw".to_string(),
                    title: "Video title".to_string(),
                    position: 0.0,
                },
                SendRequest {
                    recipient: "laptop".to_string(),
                    video_id: "aqz-KE-bpKQ".to_string(),
                    title: "Second video".to_string(),
                    position: 0.0,
                },
            ]
        );
        let toasts = send_toasts(&menu.videos, &[Ok(()), Ok(())], "Video Sent");
        assert_eq!(toasts.len(), 1);
        assert!(toasts[0].message.starts_with("Video Sent"));
    }

    #[test]
    fn a_partial_bulk_send_reports_which_videos_succeeded_and_failed() {
        let menu = get_tab_device_menu(
            true,
            true,
            &[
                tab(
                    "/watch/jNQXAC9IVRw?timestamp=12",
                    "Video",
                    Some("Video title"),
                ),
                tab("/watch/aqz-KE-bpKQ", "Second video", None),
                tab("/watch/dQw4w9WgXcQ", "Third video", None),
            ],
            &laptop(),
        )
        .unwrap();
        let toasts = send_toasts(
            &menu.videos,
            &[Ok(()), Err("Device unavailable".to_string()), Ok(())],
            "Video Sent",
        );
        assert_eq!(toasts.len(), 2);
        assert_eq!(toasts[0].message, "Second video: Device unavailable");
        assert!(toasts[1].message.contains("(2/3)"));
        assert!(toasts[1].message.contains("Video title"));
        assert!(toasts[1].message.contains("Third video"));
        assert!(!toasts[1].message.contains("Second video"));
    }

    #[test]
    fn positions_are_the_timestamps_read_when_sending() {
        let menu = get_tab_device_menu(
            true,
            true,
            &[
                tab("/watch/jNQXAC9IVRw", "Video", None),
                tab("/watch/jNQXAC9IVRw", "Video", None),
            ],
            &laptop(),
        )
        .unwrap();
        let requests = send_requests("laptop", &menu.videos, &[Some(125.75), Some(0.0)]);
        assert_eq!(
            requests.iter().map(|r| r.position).collect::<Vec<_>>(),
            vec![125.75, 0.0]
        );
    }

    #[test]
    fn no_devices_disables_the_menu_and_a_single_failure_is_bare() {
        let menu = get_tab_device_menu(true, true, &[tab("/watch/jNQXAC9IVRw", "", Some(""))], &[])
            .unwrap();
        assert!(!menu.enabled);
        // Empty titles fall through to the path.
        assert_eq!(menu.videos[0].title, "/watch/jNQXAC9IVRw");
        let toasts = send_toasts(
            &menu.videos,
            &[Err("Device unavailable".to_string())],
            "Video Sent",
        );
        assert_eq!(
            toasts,
            vec![Toast {
                message: "Device unavailable".to_string(),
                icon: ERROR_ICON,
            }]
        );
    }
}
