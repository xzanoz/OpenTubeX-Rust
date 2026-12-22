//! Endscreen annotations, ported from `parseLocalEndscreen` in
//! `src/renderer/helpers/api/local.js`.
//!
//! Caller boundary: youtubei.js `Endscreen` elements arrive reduced to
//! [`EndscreenElement`]s. The caller reports whether the duration overlay
//! is a `ThumbnailOverlayTimeStatus` by handing its text in (the first such
//! overlay's, `Some` even when empty); rendering the annotations stays
//! with the caller.

/// One endscreen element, reduced to the fields the parser reads. Payload
/// fields are `None` when missing; an empty string is as falsy as in JS.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EndscreenElement {
    pub id: String,
    /// The element `style`, e.g. `VIDEO`, `PLAYLIST`, or `CHANNEL`.
    pub style: String,
    pub title: String,
    /// `endpoint.name`, e.g. `watchEndpoint`.
    pub endpoint_name: String,
    pub video_id: Option<String>,
    pub playlist_id: Option<String>,
    pub browse_id: Option<String>,
    pub start_ms: f64,
    pub end_ms: f64,
    pub images: Option<Vec<EndscreenImage>>,
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub aspect_ratio: f64,
    /// The first time-status overlay's text, when there is one.
    pub duration_overlay_text: Option<String>,
    pub playlist_length_text: Option<String>,
    /// `metadata.text` for channel elements.
    pub metadata_text: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EndscreenImage {
    pub width: f64,
    pub url: Option<String>,
}

/// Where an annotation leads. Only a watch route can carry a playlist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EndscreenRoute {
    Path(String),
    Watch {
        path: String,
        playlist_id: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct EndscreenAnnotation {
    pub id: String,
    /// The element style, as the annotation `type`.
    pub kind: String,
    pub title: String,
    pub video_id: Option<String>,
    pub thumbnail: String,
    pub channel_id: Option<String>,
    pub description: String,
    pub badge: String,
    pub route: EndscreenRoute,
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub aspect_ratio: f64,
    /// Seconds, from `start_ms`.
    pub start_time: f64,
    /// Seconds, from `end_ms`.
    pub end_time: f64,
}

fn present(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|value| !value.is_empty())
}

/// The annotations of an endscreen, dropping elements without a route, a
/// thumbnail, or valid geometry and timing. No endscreen, no annotations.
pub fn parse_local_endscreen(elements: Option<&[EndscreenElement]>) -> Vec<EndscreenAnnotation> {
    elements
        .unwrap_or(&[])
        .iter()
        .filter_map(parse_element)
        .collect()
}

fn parse_element(element: &EndscreenElement) -> Option<EndscreenAnnotation> {
    let video_id = present(&element.video_id);
    let playlist_id = present(&element.playlist_id);
    let browse_id = present(&element.browse_id);

    let route = if playlist_id.is_some()
        && (element.style == "PLAYLIST"
            || element.endpoint_name == "watchEndpoint"
            || element.endpoint_name == "watchPlaylistEndpoint")
        && (element.style == "PLAYLIST"
            || !(element.endpoint_name == "watchEndpoint" && video_id.is_some()))
    {
        Some(EndscreenRoute::Path(format!(
            "/playlist/{}",
            playlist_id.unwrap()
        )))
    } else if element.endpoint_name == "watchEndpoint" && video_id.is_some() {
        Some(EndscreenRoute::Watch {
            path: format!("/watch/{}", video_id.unwrap()),
            playlist_id: playlist_id.map(str::to_owned),
        })
    } else if element.endpoint_name == "browseEndpoint" && browse_id.is_some() {
        let browse_id = browse_id.unwrap();
        Some(EndscreenRoute::Path(if element.style == "CHANNEL" {
            format!("/channel/{browse_id}")
        } else {
            format!("/playlist/{browse_id}")
        }))
    } else {
        None
    }?;

    let start_time = element.start_ms / 1000.0;
    let end_time = element.end_ms / 1000.0;
    let images = element.images.as_deref().unwrap_or(&[]);
    let thumbnail = images
        .iter()
        .find(|image| image.width <= 480.0)
        .and_then(|image| image.url.clone())
        .or_else(|| images.last().and_then(|image| image.url.clone()))
        .filter(|url| !url.is_empty())?;
    let has_valid_geometry = [
        element.left,
        element.top,
        element.width,
        element.aspect_ratio,
    ]
    .iter()
    .all(|value| value.is_finite());

    if !has_valid_geometry
        || element.width <= 0.0
        || element.aspect_ratio <= 0.0
        || !start_time.is_finite()
        || !end_time.is_finite()
        || start_time > end_time
    {
        return None;
    }

    Some(EndscreenAnnotation {
        id: element.id.clone(),
        kind: element.style.clone(),
        title: element.title.clone(),
        video_id: (element.style == "VIDEO")
            .then(|| element.video_id.clone())
            .flatten(),
        thumbnail,
        channel_id: (element.style == "CHANNEL")
            .then(|| element.browse_id.clone())
            .flatten(),
        description: if element.style == "CHANNEL" {
            element.metadata_text.clone().unwrap_or_default()
        } else {
            String::new()
        },
        badge: element
            .duration_overlay_text
            .clone()
            .or_else(|| element.playlist_length_text.clone())
            .unwrap_or_default(),
        route,
        left: element.left,
        top: element.top,
        width: element.width,
        aspect_ratio: element.aspect_ratio,
        start_time,
        end_time,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn element() -> EndscreenElement {
        EndscreenElement {
            id: "e1".into(),
            style: "VIDEO".into(),
            title: "Next".into(),
            endpoint_name: "watchEndpoint".into(),
            video_id: Some("vid".into()),
            start_ms: 1000.0,
            end_ms: 11000.0,
            images: Some(vec![EndscreenImage {
                width: 320.0,
                url: Some("thumb".into()),
            }]),
            left: 0.1,
            top: 0.2,
            width: 0.3,
            aspect_ratio: 1.78,
            ..Default::default()
        }
    }

    #[test]
    fn no_endscreen_no_annotations() {
        assert!(parse_local_endscreen(None).is_empty());
        assert!(parse_local_endscreen(Some(&[])).is_empty());
    }

    #[test]
    fn watch_route_carries_its_playlist() {
        let mut with_playlist = element();
        with_playlist.playlist_id = Some("pl".into());
        with_playlist.duration_overlay_text = Some("3:21".into());
        let annotations = parse_local_endscreen(Some(&[with_playlist, element()]));
        assert_eq!(annotations.len(), 2);
        assert_eq!(
            annotations[0].route,
            EndscreenRoute::Watch {
                path: "/watch/vid".into(),
                playlist_id: Some("pl".into()),
            }
        );
        assert_eq!(annotations[0].badge, "3:21");
        assert_eq!(annotations[0].video_id.as_deref(), Some("vid"));
        assert_eq!(annotations[0].start_time, 1.0);
        assert_eq!(annotations[0].end_time, 11.0);
        assert_eq!(
            annotations[1].route,
            EndscreenRoute::Watch {
                path: "/watch/vid".into(),
                playlist_id: None,
            }
        );
        assert_eq!(annotations[1].badge, "");
        assert_eq!(annotations[1].description, "");
    }

    #[test]
    fn playlist_and_channel_routes() {
        let mut playlist = element();
        playlist.style = "PLAYLIST".into();
        playlist.playlist_id = Some("pl".into());
        playlist.playlist_length_text = Some("12 videos".into());

        let mut watch_playlist = element();
        watch_playlist.video_id = None;
        watch_playlist.playlist_id = Some("pl2".into());

        let mut channel = element();
        channel.style = "CHANNEL".into();
        channel.endpoint_name = "browseEndpoint".into();
        channel.browse_id = Some("chan".into());
        channel.metadata_text = Some("About".into());

        let mut browse_playlist = element();
        browse_playlist.style = "PLAYLIST".into();
        browse_playlist.endpoint_name = "browseEndpoint".into();
        browse_playlist.browse_id = Some("pl3".into());

        let annotations =
            parse_local_endscreen(Some(&[playlist, watch_playlist, channel, browse_playlist]));
        let routes: Vec<_> = annotations.iter().map(|a| &a.route).collect();
        assert_eq!(
            routes,
            [
                &EndscreenRoute::Path("/playlist/pl".into()),
                &EndscreenRoute::Path("/playlist/pl2".into()),
                &EndscreenRoute::Path("/channel/chan".into()),
                &EndscreenRoute::Path("/playlist/pl3".into()),
            ]
        );
        assert_eq!(annotations[0].badge, "12 videos");
        assert_eq!(annotations[0].video_id, None);
        assert_eq!(annotations[2].channel_id.as_deref(), Some("chan"));
        assert_eq!(annotations[2].description, "About");
    }

    #[test]
    fn thumbnail_is_first_narrow_enough_else_last() {
        let mut wide = element();
        wide.images = Some(vec![
            EndscreenImage {
                width: 1280.0,
                url: Some("wide".into()),
            },
            EndscreenImage {
                width: 480.0,
                url: Some("fits".into()),
            },
            EndscreenImage {
                width: 320.0,
                url: Some("small".into()),
            },
        ]);
        let mut only_wide = element();
        only_wide.images = Some(vec![
            EndscreenImage {
                width: 1280.0,
                url: Some("wide".into()),
            },
            EndscreenImage {
                width: 640.0,
                url: Some("last".into()),
            },
        ]);
        // A narrow image without a URL falls back to the last image's.
        let mut narrow_without_url = element();
        narrow_without_url.images = Some(vec![
            EndscreenImage {
                width: 320.0,
                url: None,
            },
            EndscreenImage {
                width: 640.0,
                url: Some("last".into()),
            },
        ]);
        let annotations = parse_local_endscreen(Some(&[wide, only_wide, narrow_without_url]));
        let thumbnails: Vec<_> = annotations.iter().map(|a| a.thumbnail.as_str()).collect();
        assert_eq!(thumbnails, ["fits", "last", "last"]);
    }

    #[test]
    fn unusable_elements_are_dropped() {
        let mut no_route = element();
        no_route.endpoint_name = "urlEndpoint".into();
        let mut empty_video_id = element();
        empty_video_id.video_id = Some(String::new());
        let mut no_images = element();
        no_images.images = None;
        let mut empty_thumbnail = element();
        empty_thumbnail.images = Some(vec![EndscreenImage {
            width: 320.0,
            url: Some(String::new()),
        }]);
        let mut nan_left = element();
        nan_left.left = f64::NAN;
        let mut zero_width = element();
        zero_width.width = 0.0;
        let mut negative_aspect = element();
        negative_aspect.aspect_ratio = -1.0;
        let mut backwards = element();
        backwards.start_ms = 5000.0;
        backwards.end_ms = 4000.0;
        let mut infinite_end = element();
        infinite_end.end_ms = f64::INFINITY;

        let elements = [
            no_route,
            empty_video_id,
            no_images,
            empty_thumbnail,
            nan_left,
            zero_width,
            negative_aspect,
            backwards,
            infinite_end,
        ];
        assert!(parse_local_endscreen(Some(&elements)).is_empty());
    }

    #[test]
    fn empty_overlay_text_still_wins_the_badge() {
        let mut element = element();
        element.duration_overlay_text = Some(String::new());
        element.playlist_length_text = Some("12 videos".into());
        let annotations = parse_local_endscreen(Some(&[element]));
        assert_eq!(annotations[0].badge, "");
    }
}
