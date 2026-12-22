//! Port of `src/renderer/composables/useLandingPageOptions.js`.
//! Caller boundary: Vue/router/store stay with the caller. It supplies the
//! ids already filtered by `filterAvailableNavigationItems`
//! (`src/navigationAvailability.js`, ported separately), the router's
//! routes, the icon-by-id map built from `NAVIGATION_ITEM_DEFINITIONS`, and
//! `translateWindowTitle`; this module derives the parallel name/value/icon
//! lists for the landing-page picker.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LandingRoute<'a> {
    pub path: &'a str,
    pub title: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LandingPageOptions<'a> {
    pub names: Vec<String>,
    /// Route paths without their first character, so Vue never parses `/`.
    pub values: Vec<&'a str>,
    pub icons: Vec<Option<[&'a str; 2]>>,
}

/// JS `path.slice(1)`: drop the first character, whatever it is; an empty
/// path stays empty.
fn slice_first(path: &str) -> &str {
    match path.char_indices().nth(1) {
        Some((index, _)) => &path[index..],
        None => "",
    }
}

pub fn landing_page_options<'a>(
    filtered_ids: &[&str],
    routes: &[LandingRoute<'a>],
    icons_by_id: &[(&str, [&'a str; 2])],
    translate_title: impl Fn(&str) -> String,
) -> LandingPageOptions<'a> {
    // JS Maps: a repeated key keeps its first position, last value wins.
    let mut route_by_path: Vec<(&str, LandingRoute<'a>)> = Vec::new();
    for route in routes {
        let key = slice_first(route.path);
        match route_by_path
            .iter_mut()
            .find(|(existing, _)| *existing == key)
        {
            Some(entry) => entry.1 = *route,
            None => route_by_path.push((key, *route)),
        }
    }
    let pages: Vec<LandingRoute<'a>> = filtered_ids
        .iter()
        .filter_map(|id| {
            route_by_path
                .iter()
                .find(|(key, _)| key == id)
                .map(|(_, route)| *route)
        })
        .collect();
    let values: Vec<&str> = pages.iter().map(|route| slice_first(route.path)).collect();
    let icons = values
        .iter()
        .map(|id| {
            icons_by_id
                .iter()
                .rev()
                .find(|(key, _)| key == id)
                .map(|(_, icon)| *icon)
        })
        .collect();
    LandingPageOptions {
        names: pages
            .iter()
            .map(|route| translate_title(route.title))
            .collect(),
        values,
        icons,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn routes() -> Vec<LandingRoute<'static>> {
        vec![
            LandingRoute {
                path: "/home",
                title: "Home",
            },
            LandingRoute {
                path: "/history",
                title: "History",
            },
            LandingRoute {
                path: "/watch/:id",
                title: "Watch",
            },
        ]
    }

    #[test]
    fn pages_follow_filtered_order_and_drop_unknown_ids() {
        let options = landing_page_options(
            &["history", "nope", "home"],
            &routes(),
            &[("home", ["fas", "house"])],
            |title| format!("T:{title}"),
        );
        assert_eq!(options.values, ["history", "home"]);
        assert_eq!(options.names, ["T:History", "T:Home"]);
        assert_eq!(options.icons, [None, Some(["fas", "house"])]);
    }

    #[test]
    fn values_drop_exactly_one_leading_character() {
        let routes = [
            LandingRoute {
                path: "/",
                title: "Root",
            },
            LandingRoute {
                path: "plain",
                title: "Plain",
            },
            LandingRoute {
                path: "",
                title: "Empty",
            },
        ];
        let options = landing_page_options(&["", "lain"], &routes, &[], |t| t.to_string());
        // "/" and "" both key as ""; the later route wins the Map entry.
        assert_eq!(options.values, ["", "lain"]);
        assert_eq!(options.names, ["Empty", "Plain"]);
    }

    #[test]
    fn duplicate_route_and_icon_keys_take_the_last_value() {
        let routes = [
            LandingRoute {
                path: "/home",
                title: "Old",
            },
            LandingRoute {
                path: "/home",
                title: "New",
            },
        ];
        let icons = [("home", ["fas", "house"]), ("home", ["far", "star"])];
        let options = landing_page_options(&["home"], &routes, &icons, |t| t.to_string());
        assert_eq!(options.names, ["New"]);
        assert_eq!(options.icons, [Some(["far", "star"])]);
    }

    #[test]
    fn repeated_ids_repeat_and_empty_inputs_stay_empty() {
        let options = landing_page_options(&["home", "home"], &routes(), &[], |t| t.to_string());
        assert_eq!(options.values, ["home", "home"]);
        let options = landing_page_options(&[], &routes(), &[], |t| t.to_string());
        assert!(options.names.is_empty() && options.values.is_empty() && options.icons.is_empty());
    }
}
