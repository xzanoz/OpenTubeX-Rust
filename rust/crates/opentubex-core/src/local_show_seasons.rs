//! Port of `parseLocalShowSeasons` in
//! `src/renderer/helpers/api/local-feed-parsers.js`, reduced to the
//! sub-menu item fields it reads. The unit tests below mirror
//! `tests/unit/local-show-seasons.test.mjs`.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SubMenuItem {
    pub title: Option<String>,
    /// `endpoint.metadata.url`
    pub url: Option<String>,
    /// `endpoint.payload.params`
    pub params: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShowSeason {
    /// The number YouTube's show links name the season by.
    pub season: String,
    pub title: String,
    /// The browse parameters that list the season's episodes.
    pub params: String,
}

/// The seasons a show playlist's show page lists. Playlists that aren't
/// shows list "All episodes" and similar entries there instead, which name
/// no season.
pub fn parse_local_show_seasons(items: &[SubMenuItem]) -> Vec<ShowSeason> {
    items
        .iter()
        .filter_map(|item| {
            let url = item.url.as_deref()?;
            let params = item.params.as_deref()?;
            let season = query_param(url, "season").filter(|season| !season.is_empty())?;
            Some(ShowSeason {
                title: match &item.title {
                    Some(title) if !title.is_empty() => title.clone(),
                    _ => season.clone(),
                },
                season,
                params: percent_decode(params, false),
            })
        })
        .collect()
}

fn query_param(url: &str, name: &str) -> Option<String> {
    let query = url.split_once('?')?.1.split('#').next()?;
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        (percent_decode(key, true) == name).then(|| percent_decode(value, true))
    })
}

/// `decodeURIComponent`, or `URLSearchParams` decoding when `plus_as_space`.
/// shortcut: malformed `%` escapes stay literal instead of throwing like
/// JavaScript; upgrade if a caller must reject them.
fn percent_decode(text: &str, plus_as_space: bool) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
        let decoded = if bytes[i] == b'%' && i + 2 < bytes.len() {
            match (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                (Some(hi), Some(lo)) => Some(hi * 16 + lo),
                _ => None,
            }
        } else {
            None
        };
        if let Some(byte) = decoded {
            out.push(byte);
            i += 3;
        } else if plus_as_space && bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sub_menu_item(title: &str, url: &str, params: &str) -> SubMenuItem {
        SubMenuItem {
            title: Some(title.into()),
            url: Some(url.into()),
            params: Some(params.into()),
        }
    }

    #[test]
    fn lists_the_seasons_of_a_show_with_the_parameters_that_load_each_one() {
        let items = [
            sub_menu_item(
                "Season 1",
                "/show/VLPLaaaaaaaaaa?season=1&sbp=CgEx",
                "kgYWCgExGgBAAQ%3D%3D",
            ),
            sub_menu_item(
                "Season 2",
                "/show/VLPLaaaaaaaaaa?season=2&sbp=CgEy",
                "kgYWCgEyGgBAAQ%3D%3D",
            ),
        ];
        assert_eq!(
            parse_local_show_seasons(&items),
            [
                ShowSeason {
                    season: "1".into(),
                    title: "Season 1".into(),
                    params: "kgYWCgExGgBAAQ==".into(),
                },
                ShowSeason {
                    season: "2".into(),
                    title: "Season 2".into(),
                    params: "kgYWCgEyGgBAAQ==".into(),
                },
            ]
        );
    }

    #[test]
    fn lists_no_seasons_for_playlists_that_are_not_shows() {
        let items = [
            sub_menu_item(
                "All episodes",
                "/show/VLPLaaaaaaaaaa?sbp=CgtB",
                "kgYRCgtBbGxFcGlzb2RlcxoAQAE%3D",
            ),
            sub_menu_item(
                "Top episodes for you",
                "/show/VLPLaaaaaaaaaa?sbp=ChFU",
                "kgYXChFUb3BFcGlzb2Rlc0ZvcllvdRoAQAE%3D",
            ),
        ];
        assert_eq!(parse_local_show_seasons(&items), []);
    }
}
